//! One stream of the wave decoder. The game describes it in a record of 64 bytes, which it
//! and the hardware share: where the packets and the room for samples lie, where to begin,
//! which part to repeat, and how far each side has come. Found in the game's code that fills
//! and reads the record; the fields are those of the console before it, which are described
//! in public.
use super::hardware_memory::HardwareMemory;
use super::xma_packets::{PACKET_BYTE_COUNT, Packets};
use std::ops::Range;
use std::sync::atomic::{AtomicU32, Ordering};
use xma::{Frames, Overlap};

pub const RECORD_BYTE_COUNT: usize = 64;
/// Samples come and go by 256 bytes, which is a quarter of a frame of one channel.
const BLOCK_BYTE_COUNT: usize = 256;
const BLOCK_SAMPLE_COUNT: usize = 128;
const QUARTERS: usize = 4;
const FOR_EVER: u32 = 255;

#[repr(C)]
pub struct Record([AtomicU32; RECORD_BYTE_COUNT / 4]);

/// A number in the record: its word and its bits there.
struct Field(usize, Range<u32>);

const PACKET_COUNT: Field = Field(0, 0..12);
const REPEATS: Field = Field(0, 12..20);
const HAS_PACKETS: Field = Field(0, 20..21);
const ROOM: Field = Field(0, 22..27);
const WRITTEN_TO: Field = Field(0, 27..32);
const LAST_QUARTER_OF_THE_REPEAT: Field = Field(1, 12..14);
const FIRST_QUARTER_OF_THE_REPEAT: Field = Field(1, 17..20);
const QUARTERS_LEFT_OUT: Field = Field(1, 24..27);
const SAMPLE_RATE: Field = Field(1, 27..29);
const HAS_TWO_CHANNELS: Field = Field(1, 29..30);
const READ_FROM: Field = Field(2, 0..26);
const REPEAT_BEGINS: Field = Field(3, 0..26);
const REPEAT_ENDS: Field = Field(4, 0..26);
const PACKETS: Field = Field(5, 0..32);
const SAMPLES: Field = Field(7, 0..32);
const OVERLAP: Field = Field(8, 0..32);
const TAKEN_TO: Field = Field(9, 0..5);

impl Record {
    fn get(&self, field: &Field) -> u32 {
        let width = field.1.end - field.1.start;
        self.0[field.0].load(Ordering::Acquire) >> field.1.start & (u32::MAX >> (32 - width))
    }

    fn set(&self, field: &Field, value: u32) {
        let mask = u32::MAX >> (32 - (field.1.end - field.1.start)) << field.1.start;
        let word = self.0[field.0].load(Ordering::Relaxed);
        self.0[field.0].store(word & !mask | value << field.1.start & mask, Ordering::Release);
    }

    /// The game has taken `blocks` more.
    pub fn take(&self, blocks: u32) {
        let room = self.get(&ROOM).max(1);
        self.set(&TAKEN_TO, (self.get(&TAKEN_TO) + blocks) % room);
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Decoded,
    /// The game has to take samples first.
    IsFull,
    Over,
    /// Over as well, with why.
    Broken(String),
}

/// What the game carries from stream to stream in the hardware's memory, where the end of one
/// goes on in the next: here the name of what a stream has left, which stays with its voice.
pub type Name = u64;

#[derive(Default)]
pub struct Voice {
    decoder: Option<Decoder>,
    name: Name,
    /// What the stream before this one has left, for one that begins later.
    before: Option<(Name, Overlap)>,
    /// Quarters of the next frame that are not wanted.
    left_out: usize,
}

struct Decoder {
    frames: Frames,
    channel_count: usize,
    sample_rate: u32,
}

impl Voice {
    pub fn overlap(&self, name: Name) -> Option<Overlap> {
        let current = self.decoder.as_ref().filter(|_| self.name == name).map(|decoder| decoder.frames.overlap());
        current.or_else(|| self.before.as_ref().filter(|(before, _)| *before == name).map(|(_, overlap)| overlap.clone()))
    }

    /// Begins the stream of `record`, on top of `overlap`, and calls what it leaves `name`.
    pub fn begin(&mut self, record: &Record, overlap: Option<&Overlap>, name: Name) {
        self.before = self.decoder.take().map(|decoder| (self.name, decoder.frames.overlap()));
        self.name = name;
        let sample_rate = [24_000, 32_000, 44_100, 48_000][record.get(&SAMPLE_RATE) as usize];
        let channel_count = 1 + record.get(&HAS_TWO_CHANNELS) as usize;
        self.decoder = Frames::new(channel_count, sample_rate).map(|mut frames| {
            overlap.inspect(|overlap| frames.go_on_from(overlap));
            Decoder { frames, channel_count, sample_rate }
        });
        self.left_out = record.get(&QUARTERS_LEFT_OUT) as usize;
    }

    /// Decodes a frame, where there is one and room for it.
    pub fn step(&mut self, record: &Record, memory: &HardwareMemory) -> Step {
        let Some(decoder) = &mut self.decoder else { return Step::Over };
        if record.get(&HAS_PACKETS) == 0 {
            return Step::Over;
        }
        let (room, written_to) = (record.get(&ROOM), record.get(&WRITTEN_TO));
        let blocks_a_frame = QUARTERS * decoder.channel_count;
        let is_used = (written_to + room).checked_sub(record.get(&TAKEN_TO)).unwrap_or(0) % room.max(1);
        // A full ring would look like an empty one.
        if is_used as usize + blocks_a_frame >= room as usize {
            return Step::IsFull;
        }
        let packets_byte_count = record.get(&PACKET_COUNT) as usize * PACKET_BYTE_COUNT;
        let places = memory
            .bytes(record.get(&PACKETS), packets_byte_count)
            .zip(memory.bytes(record.get(&SAMPLES), room as usize * BLOCK_BYTE_COUNT));
        let Some((packets, samples)) = places else {
            record.set(&HAS_PACKETS, 0);
            return Step::Broken("its record names no memory of the hardware".to_owned());
        };
        // SAFETY: memory of the hardware, which stands as long as the process; the game leaves
        // the packets as they are until the stream is over.
        let packets = Packets(unsafe { std::slice::from_raw_parts(packets, packets_byte_count) });
        let at = record.get(&READ_FROM);
        let Some(frame) = packets.frame(at as usize) else {
            record.set(&HAS_PACKETS, 0);
            return Step::Over;
        };
        let repeats = record.get(&REPEATS);
        let is_the_repeats_last = repeats != 0 && at == record.get(&REPEAT_ENDS);
        let end = if is_the_repeats_last { record.get(&LAST_QUARTER_OF_THE_REPEAT) as usize + 1 } else { QUARTERS };
        let wanted = std::mem::take(&mut self.left_out).min(end)..end;
        let decoded = decoder.frames.decode(&frame.bytes, frame.bit_count);
        let why = decoded.as_ref().err().cloned();
        let sample = |index: usize, channel: usize| decoded.as_ref().map_or(0.0, |channels| channels[channel][index]);
        let mut block = Vec::with_capacity(BLOCK_BYTE_COUNT);
        let mut to = written_to as usize;
        for index in wanted.start * BLOCK_SAMPLE_COUNT..wanted.end * BLOCK_SAMPLE_COUNT {
            for channel in 0..decoder.channel_count {
                block.extend(((sample(index, channel) * 32_768.0).round() as i16).to_le_bytes());
            }
            if block.len() == BLOCK_BYTE_COUNT {
                // SAFETY: a block of the room, which the game does not read before it is told.
                unsafe { samples.add(to * BLOCK_BYTE_COUNT).copy_from_nonoverlapping(block.as_ptr(), BLOCK_BYTE_COUNT) };
                to = (to + 1) % room as usize;
                block.clear();
            }
        }
        if is_the_repeats_last {
            record.set(&READ_FROM, record.get(&REPEAT_BEGINS));
            self.left_out = record.get(&FIRST_QUARTER_OF_THE_REPEAT) as usize;
            if repeats != FOR_EVER {
                record.set(&REPEATS, repeats - 1);
            }
        } else if let Some(next) = frame.next {
            record.set(&READ_FROM, next as u32);
        } else {
            record.set(&HAS_PACKETS, 0);
        }
        // Last: with it the game sees the samples.
        record.set(&WRITTEN_TO, to as u32);
        match why {
            Some(why) => Step::Broken(format!("{why} ({} channels, {} Hz)", decoder.channel_count, decoder.sample_rate)),
            None => Step::Decoded,
        }
    }
}

/// Where the name of what a stream leaves lies.
///
/// # Safety
/// Only the hardware and the game's copies touch the place while a stream is not begun.
pub unsafe fn name_in(record: &Record, memory: &HardwareMemory) -> Option<*mut Name> {
    memory.bytes(record.get(&OVERLAP), size_of::<Name>()).map(<*mut u8>::cast)
}
