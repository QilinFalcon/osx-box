//! The memory that cannot be swapped out, which the game takes some 22 GB of: 30 of 32 GB wired once
//! took the whole Mac down. The rules of `launcher/scripts/play.sh` and `guard.sh`, inside the app:
//! no start with too much wired already, and a guard that closes the game before the memory runs out.
use crate::app::game::PROGRAM;
use crate::app::machine::said;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

/// Megabytes wired above which the game is not started.
pub const MOST_AT_THE_START: u64 = 5120;
/// How long a start waits for the memory of a game before it to come back.
pub const WAITS_AT_THE_START: Duration = Duration::from_secs(12);
/// Megabytes that stay unwired: `guard.sh` closes at 26 GB of 32 for eight seconds, and at 27.5 GB at once.
const LEFT_FOR_LONG: u64 = 32768 - 26624;
const LEFT_AT_ONCE: u64 = 32768 - 28160;
const SECONDS_OVER: u32 = 8;

/// From what `vm_stat` says: the size of a page in its first line, the wired pages in a later one.
pub fn megabytes_said(said: &str) -> Option<u64> {
    let number = |text: &str| text.trim().trim_end_matches('.').parse::<u64>().ok();
    let page = said.lines().next()?.split_once("page size of ")?.1.split_once(' ')?.0;
    let wired = said.lines().find_map(|line| line.strip_prefix("Pages wired down:"))?;
    Some(number(page)? * number(wired)? >> 20)
}

pub fn megabytes_wired() -> Option<u64> {
    megabytes_said(&said("/usr/bin/vm_stat", &[])?)
}

/// When the guard closes the game, for a Mac with so much memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    for_long: u64,
    at_once: u64,
}

impl Limits {
    pub fn of(memory_megabytes: u64) -> Self {
        Self { for_long: memory_megabytes.saturating_sub(LEFT_FOR_LONG), at_once: memory_megabytes.saturating_sub(LEFT_AT_ONCE) }
    }

    /// `over` counts the seconds above the lower limit, one look a second.
    fn closes(self, wired: u64, over: &mut u32) -> bool {
        *over = if wired > self.for_long { *over + 1 } else { 0 };
        *over >= SECONDS_OVER || wired > self.at_once
    }
}

/// Looks every second while the app lives, and writes what it sees into `record` as `guard.sh` does.
pub fn guard(limits: Limits, record: PathBuf) {
    std::thread::spawn(move || {
        let Ok(mut record) = File::create(record) else { return };
        let (mut over, mut looks) = (0, 0_u64);
        loop {
            let Some(wired) = megabytes_wired() else { return };
            if looks % 5 == 0 {
                drop(writeln!(record, "wired {wired} MB"));
            }
            if limits.closes(wired, &mut over) {
                drop(writeln!(record, "CLOSED at {wired} MB"));
                // As its window would end it: a game killed while the GPU works keeps its memory.
                drop(Command::new("/usr/bin/pkill").args(["-TERM", "-f", PROGRAM]).status());
            }
            looks += 1;
            std::thread::sleep(Duration::from_secs(1));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAID: &str = "Mach Virtual Memory Statistics: (page size of 16384 bytes)\nPages free:                               73512.\n\
        Pages active:                            612345.\nPages wired down:                        262144.\nPages purgeable:                           1024.\n";

    #[test]
    fn the_wired_memory_is_read_from_what_vm_stat_says() {
        assert_eq!(megabytes_said(SAID), Some(4096));
        assert_eq!(megabytes_said(&SAID.replace("16384", "4096")), Some(1024));
        assert_eq!(megabytes_said("Pages wired down: 5."), None);
        assert_eq!(megabytes_said(""), None);
    }

    #[test]
    fn with_32_gb_the_limits_are_those_of_the_script() {
        assert_eq!(Limits::of(32768), Limits { for_long: 26624, at_once: 28160 });
        assert_eq!(Limits::of(65536), Limits { for_long: 59392, at_once: 60928 });
        assert_eq!(Limits::of(16384), Limits { for_long: 10240, at_once: 11776 });
    }

    #[test]
    fn the_game_is_closed_after_eight_seconds_over_or_at_once_far_over() {
        let limits = Limits::of(32768);
        let mut over = 0;
        let closed: Vec<bool> = [27000; 7].into_iter().chain([26000]).chain([27000; 8]).map(|wired| limits.closes(wired, &mut over)).collect();
        assert_eq!(closed.iter().position(|closed| *closed), Some(15), "a second below begins the count again");
        assert!(limits.closes(28161, &mut 0));
        assert!(!limits.closes(28160, &mut 0));
    }
}
