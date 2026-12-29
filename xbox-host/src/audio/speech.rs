//! The hardware's Opus decoder: streams the game opens, one packet of 20 ms at a time, and a
//! line of results it asks for. The work is done by a thread of its own, in the order of the
//! commands: the game gives them on the thread that mixes all its sound, which has no time.
use bytemuck::{Pod, Zeroable};
use opus_pure::OpusDecoder;
use std::collections::{HashMap, VecDeque};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use thiserror::Error;

/// `kind` of a command, and of the result that says it is done.
pub const OPEN: u32 = 1;
pub const CLOSE: u32 = 2;
pub const DECODE: u32 = 3;
pub const FORGET: u32 = 5;

const RATE: i32 = 48_000;

/// The hardware's answer is never there at once, and the game counts on it: it notes that it
/// waits only after it gave the command, while another thread may already ask for answers.
const SOONEST: Duration = Duration::from_millis(1);

/// A command as the game writes it. `[u32; 2]` stands for an address, which is not aligned.
#[repr(C)]
#[derive(Clone, Copy, Debug, Zeroable, Pod)]
pub struct Command {
    pub kind: u32,
    pub stream: u32,
    _not_read: [u32; 4],
    /// Of `OPEN`.
    pub channel_count: u32,
    _rate: f32,
    _channel_count_again: u32,
    pub frame_count: u32,
    pub packet_byte_count: u32,
    pub packet: [u32; 2],
    pub room: u32,
    pub out: [u32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Zeroable, Pod)]
pub struct Answer {
    pub kind: u32,
    pub stream: u32,
    _not_read: [u32; 11],
    pub byte_count: u32,
    _not_read_either: [u32; 2],
}

#[derive(Debug, Error)]
pub enum NotDecoded {
    #[error("the stream is not open")]
    NotOpen,
    #[error("Opus: {0}")]
    Opus(#[from] opus_pure::Error),
    #[error("command {0} is not known")]
    NotKnown(u32),
}

/// A command with the packet it names and the room for its frame. Both lie in memory the game
/// leaves alone until it has the answer.
pub struct Work {
    pub command: Command,
    pub packet: &'static [u8],
    pub out: &'static mut [f32],
}

#[derive(Default)]
struct Decoders(HashMap<u32, OpusDecoder>);

impl Decoders {
    fn stream(&mut self, stream: u32) -> Result<&mut OpusDecoder, NotDecoded> {
        self.0.get_mut(&stream).ok_or(NotDecoded::NotOpen)
    }

    fn run(&mut self, Work { command, packet, out }: Work) -> Result<(), NotDecoded> {
        match command.kind {
            OPEN => {
                self.0.insert(command.stream, OpusDecoder::new(RATE, command.channel_count as usize)?);
            }
            CLOSE => {
                self.0.remove(&command.stream);
            }
            FORGET => self.stream(command.stream)?.reset_state()?,
            DECODE => {
                out.fill(0.0);
                let decoder = self.stream(command.stream)?;
                decoder.decode(packet, out.len() / decoder.channels(), out)?;
            }
            other => return Err(NotDecoded::NotKnown(other)),
        }
        Ok(())
    }
}

/// What the packets have taken, for the record of a run.
#[derive(Clone, Copy, Debug, Default)]
pub struct Spent {
    pub packet_count: u32,
    pub all: Duration,
    pub longest: Duration,
    /// From the command to the end of its work.
    pub longest_wait: Duration,
}

#[derive(Default)]
struct Done {
    answers: VecDeque<(Instant, Answer)>,
    spent: Spent,
}

/// The thread ends when this is let go.
pub struct Streams {
    to_do: Sender<(Instant, Work)>,
    done: Arc<Mutex<Done>>,
}

fn locked(done: &Mutex<Done>) -> MutexGuard<'_, Done> {
    done.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Streams {
    /// `begins` is called on the new thread, `not_done` there for each command that failed.
    pub fn new(begins: fn(), not_done: fn(NotDecoded)) -> Self {
        let (to_do, work) = channel::<(Instant, Work)>();
        let done = Arc::<Mutex<Done>>::default();
        let answers = Arc::clone(&done);
        std::thread::spawn(move || {
            begins();
            let mut decoders = Decoders::default();
            for (given, work) in work {
                let Command { kind, stream, .. } = work.command;
                let byte_count = size_of_val(work.out) as u32;
                let start = Instant::now();
                // Every command is answered, whatever became of it: the game waits for the
                // answer, and a packet that cannot be decoded is silence of its length.
                decoders.run(work).unwrap_or_else(not_done);
                let mut done = locked(&answers);
                done.answers.push_back((given + SOONEST, Answer { kind, stream, byte_count, ..Zeroable::zeroed() }));
                if kind == DECODE {
                    let (took, spent) = (start.elapsed(), &mut done.spent);
                    spent.packet_count += 1;
                    spent.all += took;
                    spent.longest = spent.longest.max(took);
                    spent.longest_wait = spent.longest_wait.max(given.elapsed());
                }
            }
        });
        Self { to_do, done }
    }

    /// False where the thread is gone.
    pub fn give(&self, work: Work) -> bool {
        self.to_do.send((Instant::now(), work)).is_ok()
    }

    pub fn answer_count(&self, now: Instant) -> usize {
        locked(&self.done).answers.partition_point(|(from, _)| *from <= now)
    }

    pub fn next_answer(&self, now: Instant) -> Option<Answer> {
        locked(&self.done).answers.pop_front_if(|(from, _)| *from <= now).map(|(_, answer)| answer)
    }

    pub fn spent(&self) -> Spent {
        locked(&self.done).spent
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(kind: u32, stream: u32) -> Command {
        Command { kind, stream, channel_count: 1, frame_count: 960, ..Zeroable::zeroed() }
    }

    static NOT_DONE: Mutex<Vec<String>> = Mutex::new(Vec::new());

    #[test]
    fn every_command_is_answered_in_its_turn_and_not_before_its_time() {
        // One byte: a frame of 20 ms of full band without contents, which is silence.
        const EMPTY_FRAME: &[u8] = &[0xF8];
        let streams = Streams::new(|| {}, |why| NOT_DONE.lock().unwrap().push(why.to_string()));
        let give = |kind, stream, packet, count| {
            let out = vec![1.0; count].leak();
            let at = out.as_ptr();
            assert!(streams.give(Work { command: command(kind, stream), packet, out }));
            at
        };
        let before = Instant::now();
        give(OPEN, 7, &[], 0);
        let decoded = give(DECODE, 7, EMPTY_FRAME, 960);
        let silent = give(DECODE, 8, EMPTY_FRAME, 960);
        give(CLOSE, 7, &[], 0);
        give(9, 7, &[], 0);
        let later = before + Duration::from_secs(5);
        while streams.answer_count(later) < 5 {
            assert!(Instant::now() < later, "no answer came");
            std::thread::yield_now();
        }
        assert_eq!(streams.next_answer(before), None);
        let answers: Vec<_> =
            std::iter::from_fn(|| streams.next_answer(later)).map(|answer| (answer.kind, answer.stream, answer.byte_count)).collect();
        assert_eq!(answers, [(OPEN, 7, 0), (DECODE, 7, 3840), (DECODE, 8, 3840), (CLOSE, 7, 0), (9, 7, 0)]);
        assert_eq!(*NOT_DONE.lock().unwrap(), ["the stream is not open", "command 9 is not known"]);
        for out in [decoded, silent] {
            // SAFETY: memory that is never given back, and its command is answered.
            let loudest = unsafe { std::slice::from_raw_parts(out, 960) }.iter().fold(0.0_f32, |most, sample| most.max(sample.abs()));
            assert!(loudest < 1e-4, "{loudest}");
        }
        assert_eq!(streams.spent().packet_count, 2);
    }

    /// Prints what a packet takes; the trial says the same for the build the game has.
    #[test]
    fn a_packet_takes_far_less_than_its_time() {
        let mut encoder = opus_pure::OpusEncoder::new(RATE, 1, opus_pure::Application::Audio).unwrap();
        let mut decoders = Decoders::default();
        decoders.run(Work { command: command(OPEN, 1), packet: &[], out: &mut [] }).unwrap();
        let packets: Vec<&'static [u8]> = (0..200)
            .map(|packet| {
                let sound: Vec<f32> =
                    (0..960).map(|at| ((packet * 960 + at) as f32 * 0.05).sin() * 0.4 + ((at * at) as f32).sin() * 0.1).collect();
                let mut bytes = vec![0; 1500];
                let byte_count = encoder.encode(&sound, 960, &mut bytes).unwrap();
                bytes.truncate(byte_count);
                &*bytes.leak()
            })
            .collect();
        let out = vec![0.0; 960].leak();
        let start = Instant::now();
        for packet in packets {
            // SAFETY: one command at a time.
            let out = unsafe { std::slice::from_raw_parts_mut(out.as_mut_ptr(), out.len()) };
            decoders.run(Work { command: command(DECODE, 1), packet, out }).unwrap();
        }
        let each = start.elapsed() / 200;
        println!("a packet takes {each:?}");
        assert!(out.iter().any(|sample| *sample != 0.0) && each < Duration::from_millis(2));
    }

    #[test]
    fn the_records_have_the_games_layout() {
        assert_eq!(std::mem::offset_of!(Command, channel_count), 0x18);
        assert_eq!(std::mem::offset_of!(Command, frame_count), 0x24);
        assert_eq!(std::mem::offset_of!(Command, packet), 0x2C);
        assert_eq!(std::mem::offset_of!(Command, out), 0x38);
        assert_eq!((std::mem::offset_of!(Answer, byte_count), size_of::<Answer>()), (0x34, 0x40));
    }
}
