//! The disk the converted data needs, worked out before anything is written, and the words the user
//! is asked with. The game's textures are converted once ahead of time (`asset-converter`), into a folder
//! beside the game; its archives are read as they came.
use crate::app::game::Game;
use crate::app::machine::said;
use crate::app::state::{QUIT, Tile};
use std::fs::Metadata;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

const GB: u64 = 1_000_000_000;
/// The tried version: its folder, and its data converted.
const TRIED_GAME: u64 = 209 * GB;
const TRIED_CONVERTED: u64 = 80 * GB;
/// Left free on the disk, whatever else: the converter stops there too.
pub const KEPT_FREE: u64 = 30 * GB;
/// Bytes of the whole game's folder for each second of setup: its 58 GB of textures take about a minute and a
/// half on an M6's own disk, the shaders beside them two to three (2 Jan 2027). Half of that pace, for a Mac or
/// a disk that is slower: five minutes for the tried version.
const GUESSED_PACE: u64 = 700_000_000;

pub const CONVERT: Tile = Tile { action: "convert", label: "Set Up" };
pub const ANOTHER_DISK: Tile = Tile { action: "choose-disk", label: "Use Another Disk" };

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Disk {
    /// As the user knows it.
    pub name: String,
    pub all: u64,
    pub free: u64,
}

/// From what `df -kP` says of a folder: a line of titles, then the disk's.
pub fn disk_said(said: &str) -> Option<Disk> {
    let mut words = said.lines().nth(1)?.split_whitespace();
    let mut kilobytes = |nth| words.nth(nth)?.parse::<u64>().ok();
    let (all, free) = (kilobytes(1)?, kilobytes(1)?);
    // The share that is used, then where the disk is mounted, which may have spaces.
    let mounted = words.skip(1).collect::<Vec<_>>().join(" ");
    let name = match mounted.strip_prefix("/Volumes/") {
        Some(name) => format!("the disk \u{201c}{name}\u{201d}"),
        None => "this Mac's disk".to_owned(),
    };
    Some(Disk { name, all: all * 1024, free: free * 1024 })
}

/// The disk a folder lies on, or will lie on once it is made.
pub fn disk_of(folder: &Path) -> Option<Disk> {
    let there = folder.ancestors().find(|folder| folder.exists())?;
    disk_said(&said("/bin/df", &["-kP", there.to_str()?])?)
}

/// What the files of a folder take, each by `of`; without the folder `except`, and without following links.
fn byte_count(folder: &Path, except: Option<&Path>, of: fn(&Metadata) -> u64) -> u64 {
    let Ok(entries) = std::fs::read_dir(folder) else { return 0 };
    let sizes = entries.flatten().map(|entry| match entry.metadata() {
        Ok(file) if file.is_dir() && Some(entry.path().as_path()) != except => byte_count(&entry.path(), except, of),
        Ok(file) if file.is_file() => of(&file),
        _ => 0,
    });
    sizes.sum()
}

/// The game's folder by the lengths of its files: a file whose disk was given back counts whole.
pub fn game_byte_count(game: &Path, light_packs: &Path) -> u64 {
    byte_count(game, Some(light_packs), Metadata::len)
}

/// What is converted already, by the disk it takes.
pub fn converted_byte_count(light_packs: &Path) -> u64 {
    byte_count(light_packs, None, |file| file.blocks() * 512)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Space {
    pub disk: Disk,
    /// The game's folder.
    pub game: u64,
    /// The converted data when all is made, and what is there of it.
    pub whole: u64,
    pub there: u64,
}

/// The size of the converted data: known for the tried version, by the size of the game's folder for another.
pub fn converted_whole(game: Game, game_byte_count: u64) -> u64 {
    match game {
        Game::Tried => TRIED_CONVERTED,
        _ => (u128::from(game_byte_count) * u128::from(TRIED_CONVERTED) / u128::from(TRIED_GAME)) as u64,
    }
}

fn gb_up(byte_count: u64) -> u64 {
    byte_count.div_ceil(GB)
}

/// Roughly, as one says it.
fn time_in_words(seconds: u64) -> String {
    match seconds.div_ceil(60) {
        minutes if minutes < 45 => format!("{} minutes", minutes.next_multiple_of(5).max(5)),
        minutes => match (minutes + 30) / 60 {
            1 => "1 hour".to_owned(),
            hours => format!("{hours} hours"),
        },
    }
}

impl Space {
    /// The disk that is still to be written.
    pub fn takes(&self) -> u64 {
        self.whole.saturating_sub(self.there)
    }

    /// What the disk lacks for it, with what is kept free.
    pub fn missing(&self) -> u64 {
        (self.takes() + KEPT_FREE).saturating_sub(self.disk.free)
    }

    fn seconds(&self) -> u64 {
        (u128::from(self.game) * u128::from(self.takes()) / u128::from(self.whole.max(1)) / u128::from(GUESSED_PACE)) as u64
    }

    fn says(&self) -> Vec<String> {
        let (takes, free, disk) = (gb_up(self.takes()), self.disk.free / GB, &self.disk.name);
        match self.missing() {
            0 => {
                let time = time_in_words(self.seconds());
                let rest = if self.there == 0 { "This takes" } else { "Part of it is done. The rest takes" };
                vec![format!(
                    "Your Mac prepares the game once, so that it loads fast. {rest} about {time} and {takes} GB of space. You have {free} GB free on {disk}."
                )]
            }
            missing => {
                let kept = KEPT_FREE / GB;
                vec![
                    format!("Setup needs {takes} GB and keeps {kept} GB free, and {disk} has {free} GB free."),
                    format!("Free up {} GB, or keep the game\u{2019}s setup files on another disk.", gb_up(missing)),
                ]
            }
        }
    }

    /// The screen that asks.
    pub fn shown(&self) -> Shown {
        let is_enough = self.missing() == 0;
        Shown {
            missing_gb: gb_up(self.missing()),
            says: self.says(),
            tiles: if is_enough { vec![CONVERT, ANOTHER_DISK] } else { vec![ANOTHER_DISK, QUIT] },
        }
    }
}

/// The storage screen: the words, and what can be chosen.
#[derive(Debug)]
pub struct Shown {
    pub missing_gb: u64,
    pub says: Vec<String>,
    pub tiles: Vec<Tile>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn space(free_gb: u64, there_gb: u64) -> Space {
        let disk = Disk { name: "this Mac's disk".into(), all: 2000 * GB, free: free_gb * GB };
        Space { disk, game: TRIED_GAME, whole: TRIED_CONVERTED, there: there_gb * GB }
    }

    #[test]
    fn the_disk_is_read_from_what_df_says() {
        let own = "Filesystem     1024-blocks      Used  Available Capacity  Mounted on\n/dev/disk3s5    1942700360 912345678 1000000000    48%    /System/Volumes/Data\n";
        assert_eq!(disk_said(own), Some(Disk { name: "this Mac's disk".into(), all: 1_942_700_360 * 1024, free: 1_024_000_000_000 }));
        let other = "Filesystem 1024-blocks Used Available Capacity Mounted on\n/dev/disk7s1 3906000000 6000000 3900000000 1% /Volumes/Fast disk\n";
        assert_eq!(disk_said(other).unwrap().name, "the disk \u{201c}Fast disk\u{201d}");
        assert_eq!(disk_said("df: /nowhere: No such file or directory"), None);
    }

    #[test]
    fn the_tried_version_has_its_known_size_and_another_one_scales_with_its_folder() {
        assert_eq!(converted_whole(Game::Tried, 123), 80 * GB);
        assert_eq!(converted_whole(Game::Untried, 209 * GB), 80 * GB);
        assert_eq!(converted_whole(Game::Untried, 418 * GB), 160 * GB);
    }

    #[test]
    fn what_is_there_is_taken_off_and_30_gb_stay_free() {
        assert_eq!(space(400, 0).takes(), 80 * GB);
        assert_eq!(space(400, 0).missing(), 0);
        assert_eq!(space(110, 0).missing(), 0);
        assert_eq!(space(109, 0).missing(), GB);
        assert_eq!(space(100, 0).missing(), 10 * GB);
        assert_eq!(space(100, 50).takes(), 30 * GB);
        assert_eq!(space(100, 50).missing(), 0);
        assert_eq!(space(10, 90).takes(), 0);
        assert_eq!(space(10, 90).missing(), 20 * GB, "what is kept free is missing even with all converted");
    }

    #[test]
    fn enough_room_is_asked_about_in_plain_words() {
        let shown = space(812, 0).shown();
        assert_eq!(
            shown.says,
            ["Your Mac prepares the game once, so that it loads fast. This takes about 5 minutes and 80 GB of space. You have 812 GB free on this Mac's disk."]
        );
        assert_eq!(shown.tiles, [CONVERT, ANOTHER_DISK]);
        assert_eq!(shown.missing_gb, 0);
        let resumed = space(600, 40).shown();
        assert_eq!(
            resumed.says,
            ["Your Mac prepares the game once, so that it loads fast. Part of it is done. The rest takes about 5 minutes and 40 GB of space. You have 600 GB free on this Mac's disk."]
        );
    }

    #[test]
    fn too_little_room_says_how_much_is_missing_and_offers_no_conversion() {
        let shown = space(80, 0).shown();
        assert_eq!(shown.says[0], "Setup needs 80 GB and keeps 30 GB free, and this Mac's disk has 80 GB free.");
        assert_eq!(shown.says[1], "Free up 30 GB, or keep the game\u{2019}s setup files on another disk.");
        assert_eq!(shown.tiles, [ANOTHER_DISK, QUIT]);
        assert_eq!(shown.missing_gb, 30);
    }

    #[test]
    fn a_time_is_said_roughly() {
        let said = [0, 60, 7 * 60, 44 * 60, 50 * 60, 89 * 60, 95 * 60, 4 * 3600].map(time_in_words);
        assert_eq!(said, ["5 minutes", "5 minutes", "10 minutes", "45 minutes", "1 hour", "1 hour", "2 hours", "4 hours"]);
    }

    #[test]
    fn a_folder_counts_its_files_without_the_one_left_out() {
        let folder = std::env::temp_dir().join(format!("host-app-space-{}", std::process::id()));
        let packs = folder.join("light-packs");
        std::fs::create_dir_all(packs.join("in-tiles")).unwrap();
        std::fs::create_dir_all(folder.join("data")).unwrap();
        for (file, byte_count) in [("a.rpf", 1000), ("data/b.ttpf", 500), ("light-packs/a.pieces", 70_000), ("light-packs/in-tiles/b.pieces", 9)] {
            std::fs::write(folder.join(file), vec![1; byte_count]).unwrap();
        }
        let (game, converted) = (game_byte_count(&folder, &packs), converted_byte_count(&packs));
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(game, 1500);
        assert!((70_009..200_000).contains(&converted), "{converted} bytes of disk");
    }
}
