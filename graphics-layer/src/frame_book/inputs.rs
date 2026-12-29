//! What a draw or a dispatch READS, for the frame book, on request only: a tool for finding
//! which number or texture a program gets wrong. It changes nothing of what the layer draws.
//!
//! - **Asked by the file of requests** beside the book (`<book>.wanted`, as `pictures`).
//!   One line: `inputs of <place> [<place> ...]`, with `for <frames> frames` and
//!   `after <count> draws` behind it or not, in this order. A place as the book says it
//!   (`+0x...`): of a pass for its draws, of the call for a dispatch. One frame unless said;
//!   `after`: it begins once a frame of more draws than the count was shown.
//! - **What is written**, to `<book>.inputs`: for the first draw or dispatch of a frame
//!   recorded at each place, everything bound for its program as the layer staged it
//!   (`Inputs`, gathered by `crate::live::inputs_of_a_piece`): the constants, each root
//!   buffer with its first bytes, each table slot by slot as the layer's heap of views
//!   holds it. What a program reads and that shows nothing stands in capitals.
//! - **The bytes are the CPU's at the time of recording.** The GPU runs the piece later and
//!   may see later bytes.
//! - **No cost while nothing is asked**: who records asks one flag.
//!
//! NOT SAID: the samplers, the vertex and index buffers, the targets (`pictures` has them),
//! the name of the translated program (the layer knows its pipeline by the game's object
//! alone), and what a slot's texture holds.
use super::pictures::beside;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// The first bytes said of a root buffer, and of a buffer in a slot. Choices.
pub const BYTES_OF_A_ROOT_BUFFER: usize = 1024;
pub const BYTES_OF_A_BUFFER_IN_A_SLOT: usize = 2048;
/// The most slots of one table that are said. A choice: a bound on the file.
pub const MOST_SLOTS_OF_A_TABLE: u32 = 256;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wanted {
    pub places: Vec<String>,
    pub frames: u32,
    /// Once a frame of at least this many draws was shown.
    pub least_draws: u64,
}

/// What the text of a request asks for; nothing where it is no request for inputs.
pub fn wanted_of(text: &str) -> Option<Wanted> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let ["inputs", "of", rest @ ..] = words.as_slice() else {
        return None;
    };
    let place_count = rest.iter().take_while(|word| word.starts_with("+0x")).count();
    let (places, rest) = rest.split_at(place_count);
    let (frames, rest) = match rest {
        ["for", frames, "frames", rest @ ..] => (frames.parse().ok().filter(|frames| *frames > 0)?, rest),
        rest => (1, rest),
    };
    let least_draws = match rest {
        [] => 0,
        ["after", count, "draws"] => count.parse::<u64>().ok()?.checked_add(1)?,
        _ => return None,
    };
    (!places.is_empty()).then(|| Wanted {
        places: places.iter().map(|place| place.to_string()).collect(),
        frames,
        least_draws,
    })
}

/// The first bytes of memory of the game's, as the CPU found them when the piece was
/// recorded; nothing where they could not be read.
pub type BytesRead = Option<Vec<u8>>;

#[derive(Clone, Debug, PartialEq)]
pub enum Shows {
    /// Nothing a program could read: no bytes, or nothing of a texture's shape.
    Nothing,
    Buffer {
        /// Where the program finds the bytes, and how many.
        address_for_the_gpu: u64,
        byte_count: u64,
        /// The game's address of the first byte, as the record said it; 0: not said.
        address_of_the_game: u64,
        /// It is read or written through a texture buffer, which has addresses of its own.
        is_typed: bool,
        bytes: BytesRead,
    },
    Texture {
        /// Whose it is among the layer's owners of textures, and the owner's number of it.
        owner: Option<(&'static str, u64)>,
        /// Its size, layers, levels and format, where its owner says them.
        said: Option<String>,
        /// The handle a program samples it by.
        handle: u64,
        least_level: f32,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    pub slot: u32,
    /// Its place in the table.
    pub place_in_the_table: u32,
    /// The mark's reason; nothing: the layer's.
    pub not_the_layers: Option<&'static str>,
    pub shows: Shows,
    pub stride_word: u32,
    /// The four words a program finds that reads the view as numbers.
    pub read_as_numbers: [u32; 4],
}

#[derive(Clone, Debug, PartialEq)]
pub enum Table {
    /// Not a table of the layer's heap of views (one of samplers), or no heap yet.
    NotInTheHeap,
    Slots {
        first_slot: u32,
        /// Whether a fill or a build of the table was heard, and what else is noted of it.
        noted: String,
        slots: Vec<Slot>,
        /// Slots past `MOST_SLOTS_OF_A_TABLE` are not said.
        more_slots: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Argument {
    Constants(Vec<u32>),
    RootBuffer { address: u64, bytes: BytesRead },
    Table { word: u64, table: Table },
}

/// Everything bound for the program of one draw or dispatch.
#[derive(Clone, Debug, PartialEq)]
pub struct Inputs {
    pub place: String,
    /// "draw" or "dispatch".
    pub piece: &'static str,
    /// The game's object of the pipeline.
    pub pipeline: usize,
    /// By the program's parameter, in the order the game's flush sends them.
    pub arguments: Vec<(u8, Argument)>,
}

/// Words of four bytes, eight a line, as hex and as floats.
fn said_of_bytes(text: &mut String, indent: &str, bytes: &[u8]) {
    for (line, bytes) in bytes.chunks(32).enumerate() {
        let words: Vec<u32> = bytes
            .chunks_exact(4)
            .map(|word| u32::from_le_bytes(word.try_into().expect("four bytes")))
            .collect();
        let hex: Vec<String> = words.iter().map(|word| format!("{word:08x}")).collect();
        let floats: Vec<String> = words.iter().map(|word| format!("{:.6e}", f32::from_bits(*word))).collect();
        let _ = writeln!(text, "{indent}+{:#05x}: {} | {}", line * 32, hex.join(" "), floats.join(" "));
    }
}

fn said_of_bytes_read(text: &mut String, indent: &str, bytes: &BytesRead) {
    match bytes {
        Some(bytes) => said_of_bytes(text, indent, bytes),
        None => {
            let _ = writeln!(text, "{indent}NOT READABLE BY THE CPU");
        }
    }
}

fn said_of_a_slot(text: &mut String, slot: &Slot) {
    let mark = slot
        .not_the_layers
        .map_or("the layer's".to_string(), |reason| format!("MARKED: {reason}"));
    let numbers = slot.read_as_numbers.map(|word| format!("{word:#x}")).join(" ");
    let _ = write!(text, "    slot {} (heap slot {}): {mark}; ", slot.place_in_the_table, slot.slot);
    match &slot.shows {
        Shows::Nothing => {
            let _ = writeln!(text, "SHOWS NOTHING; read as numbers {numbers}");
        }
        Shows::Buffer {
            address_for_the_gpu,
            byte_count,
            address_of_the_game,
            is_typed,
            bytes,
        } => {
            let _ = writeln!(
                text,
                "a {}buffer, for the GPU at {address_for_the_gpu:#x}, {byte_count} bytes, stride word {:#x}, the game's address {address_of_the_game:#x}; read as numbers {numbers}",
                if *is_typed { "typed " } else { "" },
                slot.stride_word
            );
            if *address_of_the_game != 0 {
                said_of_bytes_read(text, "      ", bytes);
            }
        }
        Shows::Texture {
            owner,
            said,
            handle,
            least_level,
        } => {
            let owner = owner.map_or("OF NO OWNER THE HEAP KNOWS".to_string(), |(owner, number)| {
                format!("of {owner}, its number {number:#x}")
            });
            let said = said.as_deref().unwrap_or("size and format not said by its owner");
            let _ = writeln!(
                text,
                "a texture {owner}; {said}; handle {handle:#x}, least level {least_level}; read as numbers {numbers}"
            );
        }
    }
}

/// The text of `inputs`, recorded in the frame `frame`.
pub fn text_of(frame: u64, inputs: &Inputs) -> String {
    let mut text = String::new();
    let _ = writeln!(
        text,
        "frame {frame}, {} at {}, pipeline object {:#x} (the translated program's name is not known to the layer)",
        inputs.piece, inputs.place, inputs.pipeline
    );
    for (parameter, argument) in &inputs.arguments {
        match argument {
            Argument::Constants(words) => {
                let _ = writeln!(text, "  parameter {parameter}: {} root constant words", words.len());
                let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
                said_of_bytes(&mut text, "    ", &bytes);
            }
            Argument::RootBuffer { address: 0, .. } => {
                let _ = writeln!(text, "  parameter {parameter}: A ROOT BUFFER, NOTHING BOUND");
            }
            Argument::RootBuffer { address, bytes } => {
                let _ = writeln!(text, "  parameter {parameter}: a root buffer at {address:#x}");
                said_of_bytes_read(&mut text, "    ", bytes);
            }
            Argument::Table {
                word,
                table: Table::NotInTheHeap,
            } => {
                let _ = writeln!(
                    text,
                    "  parameter {parameter}: a table at {word:#x}, not in the layer's heap of views (of samplers, or no heap)"
                );
            }
            Argument::Table {
                word,
                table:
                    Table::Slots {
                        first_slot,
                        noted,
                        slots,
                        more_slots,
                    },
            } => {
                let _ = writeln!(
                    text,
                    "  parameter {parameter}: a table at {word:#x}, from heap slot {first_slot}; {noted}"
                );
                slots.iter().for_each(|slot| said_of_a_slot(&mut text, slot));
                if *more_slots {
                    let _ = writeln!(text, "    MORE SLOTS NOT SAID");
                }
            }
        }
    }
    text
}

const HEADER: &str = "What draws and dispatches read, as the layer staged it. The bytes of memory are the CPU's at the time of \
recording: the GPU runs the piece later and may see later bytes. Words of four bytes, as hex and as floats.\n";

/// The state of the requests: one at a time.
#[derive(Default)]
pub struct Asked {
    waiting: Option<Wanted>,
    running: Option<(Vec<String>, u32)>,
    said_this_frame: Vec<String>,
    pub requests: u64,
    pub left_out: u64,
    pub pieces_said: u64,
}

impl Asked {
    pub fn is_asked(&mut self, wanted: Wanted) {
        if self.is_asked_or_on() {
            self.left_out += 1;
        } else {
            self.requests += 1;
            self.waiting = Some(wanted);
        }
    }

    pub fn is_asked_or_on(&self) -> bool {
        self.waiting.is_some() || self.running.is_some()
    }

    /// A frame of `draws_of_the_frame_shown` draws was shown and the next begins. Whether a
    /// request that ran has ended with it.
    pub fn a_frame_begins(&mut self, draws_of_the_frame_shown: u64) -> bool {
        self.said_this_frame.clear();
        let ended = match self.running.take() {
            Some((places, frames_left)) if frames_left > 1 => {
                self.running = Some((places, frames_left - 1));
                false
            }
            Some(_) => true,
            None => false,
        };
        if self.running.is_none()
            && let Some(wanted) = self.waiting.take_if(|wanted| draws_of_the_frame_shown >= wanted.least_draws)
        {
            self.running = Some((wanted.places, wanted.frames));
        }
        ended
    }

    /// Whether the piece recorded at `place` is to be said: the first of the frame there.
    pub fn wants(&mut self, place: &str) -> bool {
        let asked = self
            .running
            .as_ref()
            .is_some_and(|(places, _)| places.iter().any(|asked| asked == place));
        let wanted = asked && !self.said_this_frame.iter().any(|said| said == place);
        if wanted {
            self.said_this_frame.push(place.to_string());
            self.pieces_said += 1;
        }
        wanted
    }
}

/// Whether a request waits or runs: all that who records asks while none does.
static ON: AtomicBool = AtomicBool::new(false);
static ASKED: Mutex<Asked> = Mutex::new(Asked {
    waiting: None,
    running: None,
    said_this_frame: Vec::new(),
    requests: 0,
    left_out: 0,
    pieces_said: 0,
});
static NOT_WRITTEN: AtomicU64 = AtomicU64::new(0);

fn asked() -> MutexGuard<'static, Asked> {
    ASKED.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn file_of_the_inputs(book: &Path) -> PathBuf {
    beside(book, "inputs")
}

fn add(text: &str) {
    let written = super::file_of_a_frame().is_some_and(|book| {
        let file = file_of_the_inputs(book);
        let header = if file.exists() { "" } else { HEADER };
        let opened = std::fs::OpenOptions::new().create(true).append(true).open(file);
        opened.and_then(|mut file| write!(file, "{header}{text}")).is_ok()
    });
    NOT_WRITTEN.fetch_add(u64::from(!written), Ordering::Relaxed);
}

/// The text of a request was read. Whether it asks for inputs, and so is nobody else's.
pub(super) fn a_request_was_read(text: &str) -> bool {
    let Some(wanted) = wanted_of(text) else {
        return false;
    };
    asked().is_asked(wanted);
    ON.store(true, Ordering::Relaxed);
    true
}

/// A frame of `draws_of_the_frame_shown` draws was shown and the next begins.
pub(super) fn a_frame_begins(draws_of_the_frame_shown: u64) {
    if !ON.load(Ordering::Relaxed) {
        return;
    }
    let (ended, on) = {
        let mut asked = asked();
        (asked.a_frame_begins(draws_of_the_frame_shown), asked.is_asked_or_on())
    };
    ON.store(on, Ordering::Relaxed);
    if ended {
        add(&super::marked::text());
    }
}

pub fn is_on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// As `Asked::wants`, of the place the recorder's word `place` names.
pub fn wants(place: u64) -> Option<String> {
    let place = (super::THE_LAYER_SAYS.get().unwrap_or(&super::TheLayerSays::NOTHING).place)(place);
    asked().wants(&place).then_some(place)
}

/// The inputs of a piece `wants` answered for.
pub fn say(inputs: &Inputs) {
    add(&text_of(super::frames_shown(), inputs));
}

pub(super) fn rows() -> Vec<(&'static str, u64)> {
    let asked = asked();
    [
        ("inputs: requests", asked.requests),
        ("inputs: REQUESTS LEFT OUT: one was running", asked.left_out),
        ("inputs: draws and dispatches said", asked.pieces_said),
        ("inputs: TEXTS NOT WRITTEN", NOT_WRITTEN.load(Ordering::Relaxed)),
    ]
    .into_iter()
    .filter(|(_, count)| *count != 0)
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_names_places_and_may_say_how_many_frames_and_after_how_many_draws() {
        let places = |places: &[&str]| places.iter().map(|place| place.to_string()).collect::<Vec<_>>();
        assert_eq!(
            wanted_of("inputs of +0x35dc036\n"),
            Some(Wanted {
                places: places(&["+0x35dc036"]),
                frames: 1,
                least_draws: 0
            })
        );
        assert_eq!(
            wanted_of("inputs of +0x35dc036 +0x356cd9a for 3 frames after 500 draws"),
            Some(Wanted {
                places: places(&["+0x35dc036", "+0x356cd9a"]),
                frames: 3,
                least_draws: 501
            })
        );
        assert_eq!(
            wanted_of("inputs of +0x1 after 9 draws").map(|wanted| (wanted.frames, wanted.least_draws)),
            Some((1, 10))
        );
        for not_one in [
            "inputs of",
            "inputs of for 2 frames",
            "inputs of +0x1 for 0 frames",
            "inputs of +0x1 after 9 draws for 2 frames",
            "inputs of +0x1 and more",
            "every target",
            "watch 3 +0x1",
        ] {
            assert_eq!(wanted_of(not_one), None, "{not_one}");
        }
    }

    fn wanted(frames: u32, least_draws: u64) -> Wanted {
        Wanted {
            places: vec!["+0x10".to_string()],
            frames,
            least_draws,
        }
    }

    #[test]
    fn only_the_first_piece_of_a_frame_at_a_place_asked_is_said_for_as_many_frames_as_asked() {
        let mut asked = Asked::default();
        asked.is_asked(wanted(2, 100));
        assert!(!asked.wants("+0x10"), "it has not begun");
        assert!(!asked.a_frame_begins(99));
        assert!(!asked.wants("+0x10"), "the frame shown had too few draws");
        assert!(!asked.a_frame_begins(100));
        assert!(asked.wants("+0x10"));
        assert!(!asked.wants("+0x10"), "the second of the frame there");
        assert!(!asked.wants("+0x20"), "not asked");
        assert!(!asked.a_frame_begins(100));
        assert!(asked.wants("+0x10"), "the second frame");
        assert!(asked.a_frame_begins(100), "the request ends");
        assert!(!asked.wants("+0x10"));
        assert!(!asked.is_asked_or_on());
        assert_eq!(asked.pieces_said, 2);
    }

    #[test]
    fn a_second_request_while_one_waits_or_runs_is_left_out_and_counted() {
        let mut asked = Asked::default();
        asked.is_asked(wanted(1, 0));
        asked.is_asked(wanted(1, 0));
        assert_eq!((asked.requests, asked.left_out), (1, 1));
    }

    #[test]
    fn what_shows_nothing_or_is_marked_or_cannot_be_read_stands_in_capitals() {
        let slot = |place_in_the_table, not_the_layers, shows| Slot {
            slot: 700 + place_in_the_table,
            place_in_the_table,
            not_the_layers,
            shows,
            stride_word: 16,
            read_as_numbers: [1, 2, 3, 4],
        };
        let inputs = Inputs {
            place: "+0x10".to_string(),
            piece: "draw",
            pipeline: 0x99,
            arguments: vec![
                (0, Argument::Constants(vec![1.5f32.to_bits(), 7])),
                (1, Argument::RootBuffer { address: 0, bytes: None }),
                (
                    2,
                    Argument::RootBuffer {
                        address: 0x5000,
                        bytes: None,
                    },
                ),
                (
                    3,
                    Argument::Table {
                        word: 0x8000,
                        table: Table::Slots {
                            first_slot: 700,
                            noted: "a fill was heard".to_string(),
                            slots: vec![
                                slot(0, None, Shows::Nothing),
                                slot(
                                    1,
                                    Some("a texture none of the layer's owners has"),
                                    Shows::Texture {
                                        owner: None,
                                        said: None,
                                        handle: 0x77,
                                        least_level: 0.0,
                                    },
                                ),
                                slot(
                                    2,
                                    None,
                                    Shows::Buffer {
                                        address_for_the_gpu: 0x1_0000,
                                        byte_count: 64,
                                        address_of_the_game: 0x6000,
                                        is_typed: false,
                                        bytes: Some(2.0f32.to_le_bytes().to_vec()),
                                    },
                                ),
                            ],
                            more_slots: true,
                        },
                    },
                ),
                (
                    4,
                    Argument::Table {
                        word: 0x9000,
                        table: Table::NotInTheHeap,
                    },
                ),
            ],
        };
        let text = text_of(4909, &inputs);
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[0].starts_with("frame 4909, draw at +0x10, pipeline object 0x99"));
        assert_eq!(lines[1], "  parameter 0: 2 root constant words");
        assert_eq!(lines[2], "    +0x000: 3fc00000 00000007 | 1.500000e0 9.809089e-45");
        assert_eq!(lines[3], "  parameter 1: A ROOT BUFFER, NOTHING BOUND");
        assert_eq!(lines[4], "  parameter 2: a root buffer at 0x5000");
        assert_eq!(lines[5], "    NOT READABLE BY THE CPU");
        assert_eq!(lines[6], "  parameter 3: a table at 0x8000, from heap slot 700; a fill was heard");
        assert_eq!(
            lines[7],
            "    slot 0 (heap slot 700): the layer's; SHOWS NOTHING; read as numbers 0x1 0x2 0x3 0x4"
        );
        assert!(
            lines[8].starts_with("    slot 1 (heap slot 701): MARKED: a texture none of the layer's owners has; a texture OF NO OWNER")
        );
        assert!(lines[9].contains("a buffer, for the GPU at 0x10000, 64 bytes, stride word 0x10, the game's address 0x6000"));
        assert_eq!(lines[10], "      +0x000: 40000000 | 2.000000e0");
        assert_eq!(lines[11], "    MORE SLOTS NOT SAID");
        assert!(lines[12].ends_with("not in the layer's heap of views (of samplers, or no heap)"));
    }
}
