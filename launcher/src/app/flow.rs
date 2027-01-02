//! The way from the app's first screen to a game that may be started: the Mac is looked at, the user
//! shows where their game is, the disk is asked about, the data is converted, and the memory must be
//! free. What was chosen before is not asked again. `None` wherever the user quits.
use crate::app::data::{self, End};
use crate::app::game::{self, Game, PROGRAM};
use crate::app::places::{self, Bundle, Kept, Remembered};
use crate::app::screen::Screen;
use crate::app::space::{self, Space};
use crate::app::state::{CHECK_AGAIN, CONTINUE, Mark, QUIT, Row, State, Tile};
use crate::app::{console, machine, memory};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Instant;

const CONTINUE_ANYWAY: Tile = Tile { action: "continue", label: "Continue Anyway" };
const CHOOSE_GAME: Tile = Tile { action: "choose-game", label: "Choose Folder" };
const ANOTHER_GAME: Tile = Tile { action: "choose-game", label: "Choose Again" };
const CONVERT_AGAIN: Tile = Tile { action: "convert-again", label: "Set Up Again" };
const TRY_AGAIN: Tile = Tile { action: "check-again", label: "Try Again" };

/// All a start needs that the user or this Mac decides.
pub struct Chosen {
    /// The folder with the game's program.
    pub game: PathBuf,
    pub light_packs: PathBuf,
    pub shader_converter: PathBuf,
}

/// What can be chosen below the rows of a check: nothing goes on while something is missing.
fn tiles_below(rows: &[Row]) -> Vec<Tile> {
    let has = |mark| rows.iter().any(|row| row.mark == mark);
    match (has(Mark::Missing), has(Mark::Warning)) {
        (true, _) => vec![CHECK_AGAIN, QUIT],
        (false, true) => vec![CONTINUE_ANYWAY, QUIT],
        (false, false) => vec![CONTINUE, QUIT],
    }
}

/// The shader converter of a Mac that is fit.
fn the_mac_is_fit(screen: &Screen, bundle: &Bundle) -> Option<PathBuf> {
    loop {
        let converter = places::shader_converter(bundle, |file| file.is_file());
        let rows = machine::looked_at(converter.as_deref());
        let tiles = tiles_below(&rows);
        // A Mac with nothing to say about is not talked about.
        if let (Some(converter), true) = (&converter, rows.iter().all(|row| row.mark == Mark::Ok)) {
            return Some(converter.clone());
        }
        screen.show(&State::Checks { rows, tiles: tiles.clone() });
        match (screen.wait().as_str(), converter) {
            ("continue", Some(converter)) if tiles[0].action == "continue" => return Some(converter),
            ("quit", _) => return None,
            _ => {}
        }
    }
}

/// The folder of the user's game, and what it is where it was looked at now.
fn the_game(screen: &Screen, remembered: &Remembered) -> Option<(PathBuf, Option<Game>)> {
    if let Some(folder) = remembered.game.as_ref().filter(|folder| folder.join(PROGRAM).is_file()) {
        return Some((folder.clone(), None));
    }
    let mut found: Option<(PathBuf, Game)> = None;
    loop {
        let folder = found.as_ref().map(|(folder, _)| folder.display().to_string());
        let tiles = match found.as_ref().map(|(_, game)| *game) {
            None => vec![CHOOSE_GAME, QUIT],
            Some(Game::Absent) => vec![ANOTHER_GAME, QUIT],
            Some(Game::Tried) => vec![CONTINUE, ANOTHER_GAME, QUIT],
            Some(Game::Untried) => vec![CONTINUE_ANYWAY, ANOTHER_GAME, QUIT],
        };
        screen.show(&State::Game { folder, found: found.as_ref().map(|(_, game)| game.in_words()), tiles });
        match (screen.wait().as_str(), &found) {
            ("continue", Some((folder, game))) if *game != Game::Absent => return Some((folder.clone(), Some(*game))),
            ("choose-game", _) => {
                let Some(folder) = screen.choose_folder(&format!("Choose the folder that holds {PROGRAM}.")) else { continue };
                // Reading the program takes a moment: the folder is shown first.
                screen.show(&State::Game { folder: Some(folder.display().to_string()), found: None, tiles: Vec::new() });
                screen.heard();
                let game = game::looked_at(&folder);
                // The version this was made for needs no word.
                if game == Game::Tried {
                    return Some((folder, Some(game)));
                }
                found = Some((folder, game));
            }
            ("quit", _) => return None,
            _ => {}
        }
    }
}

fn the_space_for(game: &Path, version: Game, into: &Path) -> io::Result<Space> {
    let disk = space::disk_of(into).ok_or_else(|| io::Error::other(format!("the disk of {} cannot be read", into.display())))?;
    let in_the_game = space::game_byte_count(game, into);
    Ok(Space { disk, game: in_the_game, whole: space::converted_whole(version, in_the_game), there: space::converted_byte_count(into) })
}

/// Waits until no game runs, whose files the converter would write beside.
fn no_game_runs(screen: &Screen) -> Option<()> {
    while data::game_runs() {
        let says = "The game's data cannot be converted while the game runs. Close the game, then choose Check again.".to_owned();
        screen.show(&State::Message { title: "The game is running", says, tiles: vec![CHECK_AGAIN, QUIT] });
        if screen.wait() == "quit" {
            return None;
        }
    }
    Some(())
}

/// The folder of the converted data, when all of it is there.
fn the_data(
    screen: &Screen,
    bundle: &Bundle,
    kept: &Kept,
    remembered: &Remembered,
    game: &Path,
    version: Option<Game>,
    shader_converter: &Path,
) -> io::Result<Option<PathBuf>> {
    let before = remembered.light_packs.clone().filter(|_| remembered.game.as_deref() == Some(game));
    let mut into = before.unwrap_or_else(|| places::light_packs_beside(game));
    // Converted data that is gone is most likely on a disk that is not connected.
    while remembered.with(game, &into).is_converted {
        if into.is_dir() {
            return Ok(Some(into));
        }
        let says = format!("The converted data was at {}, and is not there now. Connect the disk it is on, then choose Check again.", into.display());
        screen.show(&State::Message { title: "The converted data is not there", says, tiles: vec![CHECK_AGAIN, CONVERT_AGAIN, QUIT] });
        match screen.wait().as_str() {
            "convert-again" => {
                into = places::light_packs_beside(game);
                break;
            }
            "quit" => return Ok(None),
            _ => {}
        }
    }
    let version = version.unwrap_or_else(|| game::looked_at(game));
    loop {
        let space = the_space_for(game, version, &into)?;
        screen.show(&State::Storage(space.shown()));
        match screen.wait().as_str() {
            "convert" if space.missing() == 0 => break,
            "choose-disk" => {
                let chosen = screen.choose_folder("Choose a disk or a folder for the converted data.");
                into = chosen.map_or(into, |chosen| places::light_packs_in(&chosen));
            }
            "quit" => return Ok(None),
            _ => {}
        }
    }
    let remembered = remembered.with(game, &into);
    std::fs::write(kept.remembered(), remembered.written())?;
    loop {
        if no_game_runs(screen).is_none() {
            return Ok(None);
        }
        let note = "You can pause at any time. Setup continues where it stopped.";
        screen.show(&State::Converting { step: 1, title: "Setting up", note, tiles: vec![data::STOP] });
        match data::convert(screen, bundle, game, &into, shader_converter, &kept.run().join("own"))? {
            End::Made => {
                std::fs::write(kept.remembered(), Remembered { is_converted: true, ..remembered.clone() }.written())?;
                return Ok(Some(into));
            }
            End::Stopped => return Ok(None),
            End::Failed(why) => {
                let (title, says) = match why.contains("disk") {
                    true => ("The disk is full", "Setup stopped so that your disk does not fill up. Free up some space, then try again: it continues where it stopped.".to_owned()),
                    false => ("Setup has stopped", format!("Try again: it continues where it stopped. If it stops again, this is what went wrong: {why}")),
                };
                screen.show(&State::Message { title, says, tiles: vec![TRY_AGAIN, QUIT] });
                if screen.wait() == "quit" {
                    return Ok(None);
                }
            }
        }
    }
}

/// Why the game is not started with so much memory wired, or nothing.
fn too_much_wired(megabytes: u64) -> Option<String> {
    (megabytes > memory::MOST_AT_THE_START).then(|| {
        format!(
            "{:.1} GB of memory are held where macOS cannot move them aside, and the game needs most of this Mac's memory: started now, it could \
             freeze the Mac. Close other programs, give a game that was just closed a moment, then choose Check again.",
            megabytes as f64 / 1024.0
        )
    })
}

/// The rule of `play.sh`: over 5 GB wired, no start. A game just closed gets a moment first.
fn the_memory_is_free(screen: &Screen) -> Option<()> {
    loop {
        let began = Instant::now();
        let refusal = loop {
            let refusal = too_much_wired(memory::megabytes_wired().unwrap_or(0));
            if refusal.is_none() || began.elapsed() > memory::WAITS_AT_THE_START {
                break refusal;
            }
            screen.heard();
        };
        let Some(says) = refusal else { return Some(()) };
        screen.show(&State::Message { title: "Too much memory is in use", says, tiles: vec![CHECK_AGAIN, QUIT] });
        if screen.wait() == "quit" {
            return None;
        }
    }
}

/// Asked at every start: which console the game plays as. Written into the run's settings.
fn the_console(screen: &Screen, kept: &Kept) -> io::Result<Option<()>> {
    let file = kept.run().join("settings.toml");
    let settings = std::fs::read_to_string(&file).unwrap_or_default();
    let (tiles, says) = console::asked(&settings, machine::memory_byte_count());
    screen.show(&State::Message { title: "Play as", says, tiles: tiles.clone() });
    loop {
        let action = screen.wait();
        if action == "quit" {
            return Ok(None);
        }
        if tiles.iter().any(|tile| tile.action == action) {
            std::fs::write(&file, console::with_the_console(&settings, &action))?;
            return Ok(Some(()));
        }
    }
}

/// Through all the screens before the start.
pub fn through(screen: &Screen, bundle: &Bundle, kept: &Kept) -> io::Result<Option<Chosen>> {
    screen.show(&State::Boot);
    loop {
        match screen.wait().as_str() {
            "begin" => break,
            "quit" => return Ok(None),
            _ => {}
        }
    }
    let Some(shader_converter) = the_mac_is_fit(screen, bundle) else { return Ok(None) };
    let remembered = Remembered::read(&std::fs::read_to_string(kept.remembered()).unwrap_or_default());
    let Some((game, version)) = the_game(screen, &remembered) else { return Ok(None) };
    let Some(light_packs) = the_data(screen, bundle, kept, &remembered, &game, version, &shader_converter)? else { return Ok(None) };
    if the_console(screen, kept)?.is_none() {
        return Ok(None);
    }
    screen.show(&State::Ready { says: "Starting\u{2026}" });
    Ok(the_memory_is_free(screen).map(|()| Chosen { game, light_packs, shader_converter }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_goes_on_while_something_is_missing_and_a_warning_can_be_passed() {
        let row = |mark| Row { name: "Memory", mark, says: String::new() };
        assert_eq!(tiles_below(&[row(Mark::Ok), row(Mark::Ok)]), [CONTINUE, QUIT]);
        assert_eq!(tiles_below(&[row(Mark::Ok), row(Mark::Warning)]), [CONTINUE_ANYWAY, QUIT]);
        assert_eq!(tiles_below(&[row(Mark::Warning), row(Mark::Missing)]), [CHECK_AGAIN, QUIT]);
    }

    #[test]
    fn over_5_gb_wired_the_game_is_not_started() {
        assert_eq!(too_much_wired(5120), None);
        assert_eq!(too_much_wired(3000), None);
        assert!(too_much_wired(5121).is_some());
        assert!(too_much_wired(7680).unwrap().starts_with("7.5 GB of memory are held where macOS cannot move them aside"));
    }
}
