//! The app's one window, which is a program of its own (`launcher/screen`, beside the launcher in the
//! bundle): dark, without a frame, full screen. It is told what to show, a line of JSON at a time on its
//! standard input, and says what the user chose, an action's name at a time on its standard output.
//! A screen that has ended says `quit` from then on.
use crate::app::state::State;
use crate::progress_window::Progress;
use serde_json::json;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Mutex;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

const BETWEEN_LOOKS: Duration = Duration::from_millis(50);
/// A screen that has not said it is ready by then is not there.
const OPENS_FOR: Duration = Duration::from_secs(20);
/// The screen's fade to black at the end, and a moment more.
const FADES_FOR: Duration = Duration::from_millis(1500);
/// Before the folder the user chose.
const FOLDER: &str = "folder\t";
const QUIT: &str = "quit";

pub struct Screen {
    program: Child,
    told: Mutex<ChildStdin>,
    heard: Receiver<String>,
}

impl Screen {
    /// Starts the screen `program` with `words`, and comes back when its window is there.
    pub fn open(program: &Path, words: &[&str]) -> Result<Self, String> {
        let not_there = |why: &dyn std::fmt::Display| format!("the app's screen at {} does not open: {why}", program.display());
        let mut child = Command::new(program).args(words).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().map_err(|why| not_there(&why))?;
        let (Some(told), Some(says)) = (child.stdin.take(), child.stdout.take()) else { return Err(not_there(&"it cannot be spoken to")) };
        let (sender, heard) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(says).lines().map_while(Result::ok) {
                if sender.send(line).is_err() {
                    return;
                }
            }
            // The screen is gone: whoever waits for the user is told so, as often as they ask.
            while sender.send(QUIT.to_owned()).is_ok() {
                std::thread::sleep(BETWEEN_LOOKS);
            }
        });
        let screen = Self { program: child, told: Mutex::new(told), heard };
        let began = Instant::now();
        loop {
            match screen.heard.recv_timeout(OPENS_FOR.saturating_sub(began.elapsed())) {
                Ok(said) if said == "ready" => return Ok(screen),
                Ok(said) if said == QUIT => return Err(not_there(&"it has ended")),
                Ok(_) => {}
                Err(_) => return Err(not_there(&"it says nothing")),
            }
        }
    }

    fn tell(&self, line: &serde_json::Value) {
        let mut told = self.told.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        // A screen that is gone is found out where the user is waited for.
        drop(writeln!(told, "{line}").and_then(|()| told.flush()));
    }

    /// An action the user chose, after a moment.
    pub fn heard(&self) -> Option<String> {
        match self.heard.recv_timeout(BETWEEN_LOOKS) {
            Ok(said) => Some(said),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => Some(QUIT.to_owned()),
        }
    }

    /// The next action, however long the user takes.
    pub fn wait(&self) -> String {
        loop {
            if let Some(said) = self.heard() {
                return said;
            }
        }
    }

    pub fn show(&self, state: &State) {
        self.tell(&json!({ "show": state.page() }));
    }

    /// How far the work of the converting screen is, with its line of words.
    pub fn progress(&self, progress: Progress, words: &str) {
        self.tell(&json!({ "progress": { "done": progress.done, "all": progress.all, "words": words } }));
    }

    /// The system's own window for choosing a folder, which the screen opens.
    pub fn choose_folder(&self, says: &str) -> Option<PathBuf> {
        self.tell(&json!({ "choose_folder": says }));
        loop {
            let said = self.wait();
            if said == QUIT {
                return None;
            }
            if let Some(folder) = said.strip_prefix(FOLDER) {
                return (!folder.is_empty()).then(|| PathBuf::from(folder));
            }
        }
    }

    /// Fades to black and ends. The game's process is the one in the Dock from here on.
    pub fn leave(mut self) {
        self.tell(&json!({ "leave": true }));
        let began = Instant::now();
        while began.elapsed() < FADES_FOR && matches!(self.program.try_wait(), Ok(None)) {
            std::thread::sleep(BETWEEN_LOOKS);
        }
        drop(self.program.kill());
        drop(self.program.wait());
    }
}
