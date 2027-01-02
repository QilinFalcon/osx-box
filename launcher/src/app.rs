//! The launcher as an app: started without a word from inside a bundle (`scripts/bundle.sh` makes one),
//! it leads through its own screens (`flow`, drawn by the program in `screen`), converts the game's data
//! and starts the game. All it needs is in the bundle, all it writes in the user's library (`places`).
//! The user brings their own copy of the game: no file of it is in the app.
mod console;
mod data;
mod flow;
mod game;
mod machine;
mod memory;
mod places;
mod screen;
mod space;
mod state;
mod with_a_password;

use crate::progress_window::Progress;
use crate::{Shown, Start, play};
use flow::Chosen;
use places::{Bundle, Kept};
use screen::Screen;
use state::State;
use std::error::Error;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Instant;

/// The app's name, here and nowhere else: `bundle.sh` reads this line.
pub const NAME: &str = "osx-box";

pub struct App(Bundle);

/// The app, where the launcher was started as one: without a word, from inside a bundle. (The screens alone,
/// with made-up numbers: the bundle's `screen --preview`.)
pub fn asked_for() -> Option<App> {
    match std::env::args_os().nth(1) {
        None => Bundle::around(&std::env::current_exe().ok()?).map(App),
        Some(_) => None,
    }
}

/// The setup's screen for the start itself: the shaders as step 2, then the way out.
struct OnTheScreen {
    screen: Option<Screen>,
}

impl Shown for OnTheScreen {
    fn shaders(&mut self, progress: &Receiver<Progress>, _game: &Path, _icon: Option<&Path>) {
        let Some(screen) = &self.screen else { return };
        let began = Instant::now();
        let mut is_shown = false;
        loop {
            if screen.heard().as_deref() == Some("quit") {
                // The converter goes on alone and ends by itself: what it has made is kept.
                std::process::exit(0);
            }
            let mut last = None;
            let ended = loop {
                match progress.try_recv() {
                    Ok(progress) => last = Some(progress),
                    Err(TryRecvError::Empty) => break false,
                    Err(TryRecvError::Disconnected) => break true,
                }
            };
            if let Some(progress) = last {
                if !is_shown {
                    let note = "Almost done: the last of the game\u{2019}s shaders.";
                    screen.show(&State::Converting { step: 2, title: "Setting up", note, tiles: Vec::new() });
                    is_shown = true;
                }
                screen.progress(progress, &progress.in_words(began.elapsed()));
            }
            if ended {
                break;
            }
        }
        screen.show(&State::Ready { says: "Starting\u{2026}" });
    }

    fn the_game_is_next(&mut self) {
        if let Some(screen) = self.screen.take() {
            screen.leave();
        }
    }
}

fn start_of(bundle: &Bundle, kept: &Kept, chosen: Chosen) -> Result<Start, Box<dyn Error>> {
    let run = kept.run().canonicalize()?;
    let mut output = std::fs::File::create(run.join("out.txt"))?;
    output.write_all(with_a_password::NotSet::looked_at().in_words().as_bytes())?;
    Ok(Start {
        wine: bundle.wine(),
        host: bundle.host(),
        converter: Some(chosen.shader_converter),
        light_packs: Some(chosen.light_packs.canonicalize()?),
        saves_from: None,
        program: chosen.game.join(game::PROGRAM).canonicalize()?,
        words: Vec::new(),
        told_besides: vec![("GRAPHICS_LAYER_FGNG_ROOT", bundle.fgng())],
        output: Some(output),
        run,
    })
}

/// Through the screens, and then the game until it ends.
fn whole(bundle: &Bundle, shown: &mut OnTheScreen) -> Result<ExitCode, Box<dyn Error>> {
    let home = PathBuf::from(std::env::var_os("HOME").ok_or("HOME names no folder")?);
    let kept = Kept::of(&home, NAME);
    std::fs::create_dir_all(kept.run())?;
    let screen = shown.screen.as_ref().ok_or("the app has no screen")?;
    let Some(chosen) = flow::through(screen, bundle, &kept)? else { return Ok(ExitCode::SUCCESS) };
    let start = start_of(bundle, &kept, chosen)?;
    memory::guard(memory::Limits::of(machine::memory_byte_count() >> 20), start.run.join("guard.txt"));
    play(&start, shown)
}

impl App {
    pub fn run(self) -> ExitCode {
        let bundle = self.0;
        // For a test without hands: words for the screen, with tabs between them (`launcher/screen/Main.swift`).
        let words = std::env::var("OSX_BOX_SCREEN_WORDS").unwrap_or_default();
        let words: Vec<&str> = words.split('\t').filter(|word| !word.is_empty()).collect();
        let screen = match Screen::open(&bundle.screen(), &words) {
            Ok(screen) => screen,
            Err(why) => {
                eprintln!("{why}");
                return ExitCode::FAILURE;
            }
        };
        let mut shown = OnTheScreen { screen: Some(screen) };
        let end = whole(&bundle, &mut shown);
        match (end, shown.screen) {
            (Ok(end), _) => end,
            // With the screen still there the user is told; later the game's own output has it.
            (Err(why), Some(screen)) => {
                screen.show(&State::Message { title: "This did not work", says: why.to_string(), tiles: vec![state::QUIT] });
                while screen.wait() != "quit" {}
                ExitCode::FAILURE
            }
            (Err(why), None) => {
                eprintln!("{why}");
                ExitCode::FAILURE
            }
        }
    }
}
