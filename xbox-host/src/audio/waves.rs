//! `AcpHal`: the memory of the sound hardware, and its XMA decoder. The decoder's streams are
//! records the game fills in itself (`xma_voice`); it says when one begins, when it has taken
//! samples and when it needs a stream no more, and sees in the record how far the decoder is.
//! One thread stands for the hardware and sleeps while no stream has room and packets.
use super::hardware_memory::HardwareMemory;
use super::xma_voice::{Name, RECORD_BYTE_COUNT, Record, Step, Voice, name_in};
use crate::refusals::refuse;
use crate::xbox_system::answers::{Object, interface};
use crate::xbox_system::codes::{Code, DONE, OUT_OF_MEMORY, WRONG_ARGUMENT};
use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc};

static MEMORY: Mutex<Option<HardwareMemory>> = Mutex::new(None);

fn memory() -> MutexGuard<'static, Option<HardwareMemory>> {
    MEMORY.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The console keeps two blocks, with and without a cache. Here it is one memory.
#[unsafe(no_mangle)]
pub extern "system" fn ApuCreateHeap(with_a_cache: u32, without: u32) -> Code {
    let Some(byte_count) = with_a_cache.checked_add(without) else {
        return WRONG_ARGUMENT;
    };
    // SAFETY: new memory at an address of Windows's choice.
    let base = unsafe { VirtualAlloc(std::ptr::null(), byte_count as usize, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) };
    if base.is_null() {
        return OUT_OF_MEMORY;
    }
    *memory() = Some(HardwareMemory::new(base.addr(), byte_count));
    DONE
}

fn take(byte_count: u32) -> *mut c_void {
    memory().as_mut().and_then(|memory| memory.take(byte_count)).map_or(null_mut(), |address| address as *mut c_void)
}

/// # Safety
/// `address` is writable; `of_the_hardware` is writable or null.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn ApuAlloc(
    address: *mut *mut c_void,
    of_the_hardware: *mut u32,
    byte_count: u32,
    _alignment: u32,
    _with_a_cache: u32,
) -> Code {
    let taken = take(byte_count);
    // SAFETY: as the caller says.
    unsafe {
        address.write(taken);
        if !of_the_hardware.is_null() {
            of_the_hardware.write(ApuMapVirtualAddress(taken));
        }
    }
    if taken.is_null() { OUT_OF_MEMORY } else { DONE }
}

#[unsafe(no_mangle)]
pub extern "system" fn ApuFree(address: *mut c_void) {
    if let Some(memory) = &mut *memory() {
        memory.give_back(address.addr());
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn ApuIsVirtualAddressValid(address: *const c_void, alignment: u32) -> bool {
    address.addr().is_multiple_of(alignment as usize) && ApuMapVirtualAddress(address) != 0
}

/// 0 for what the hardware cannot reach.
#[unsafe(no_mangle)]
pub extern "system" fn ApuMapVirtualAddress(address: *const c_void) -> u32 {
    memory().as_ref().and_then(|memory| memory.address_of_the_hardware(address.addr())).unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "system" fn ApuMapApuAddress(address: u32) -> *mut c_void {
    memory().as_ref().and_then(|memory| memory.address_of_the_program(address)).map_or(null_mut(), |address| address as *mut c_void)
}

/// How many streams the game wants of each unit of the hardware, and where they lie.
#[repr(C)]
pub struct StreamsOfTheUnits {
    _other_counts: [u32; 4],
    decoder_count: u32,
    _more_counts: [u32; 3],
    _other_streams: [*mut c_void; 3],
    decoders: *mut c_void,
}

const _: () = assert!(std::mem::offset_of!(StreamsOfTheUnits, decoders) == 0x38);

struct Streams {
    records: &'static [Record],
    voices: Vec<Voice>,
    /// Those that are begun and not over.
    running: Vec<usize>,
    /// How many were ever begun.
    begun: u64,
}

static STREAMS: Mutex<Option<Streams>> = Mutex::new(None);
static THERE_IS_WORK: Condvar = Condvar::new();

fn streams() -> MutexGuard<'static, Option<Streams>> {
    STREAMS.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Streams {
    fn begin(&mut self, index: usize) {
        let memory = memory();
        let (Some(memory), Some(record)) = (memory.as_ref(), self.records.get(index)) else { return };
        self.begun += 1;
        // Each name says whose voice keeps what it means; 0, which the game writes, means nothing.
        let count = self.voices.len() as Name;
        let name = self.begun * count + index as Name;
        // SAFETY: the stream is not begun, and the game has done its copying.
        let overlap = unsafe {
            name_in(record, memory).and_then(|place| {
                let before = place.read();
                place.write(name);
                self.voices[(before % count) as usize].overlap(before).filter(|_| before != 0)
            })
        };
        self.voices[index].begin(record, overlap.as_ref(), name);
        if !self.running.contains(&index) {
            self.running.push(index);
        }
    }

    /// A frame for the next stream that has packets and room; false where none has.
    fn step(&mut self) -> bool {
        let memory = memory();
        let Some(memory) = memory.as_ref() else { return false };
        for _ in 0..self.running.len() {
            let index = self.running.remove(0);
            let step = self.voices[index].step(&self.records[index], memory);
            if step != Step::Over {
                self.running.push(index);
            }
            match step {
                Step::Decoded => return true,
                Step::Broken(why) => {
                    refuse("a frame of XMA", why);
                    return true;
                }
                Step::IsFull | Step::Over => {}
            }
        }
        false
    }
}

/// The hardware's work. The lock is free between two frames, so the game never waits long.
fn decode() {
    let mut streams = streams();
    loop {
        if streams.as_mut().is_some_and(Streams::step) {
            drop(streams);
            streams = self::streams();
        } else {
            streams = THERE_IS_WORK.wait(streams).unwrap_or_else(PoisonError::into_inner);
        }
    }
}

/// # Safety
/// `streams` is the game's record.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn AcpHalAllocateShapeContexts(streams: *mut StreamsOfTheUnits) -> Code {
    // SAFETY: as the caller says; the new memory is zeros and stays.
    unsafe {
        let count = (*streams).decoder_count;
        let records = take(count * RECORD_BYTE_COUNT as u32);
        (*streams).decoders = records;
        if records.is_null() {
            return OUT_OF_MEMORY;
        }
        let records = std::slice::from_raw_parts(records.cast(), count as usize);
        let voices = std::iter::repeat_with(Voice::default).take(count as usize).collect();
        if self::streams().replace(Streams { records, voices, running: Vec::new(), begun: 0 }).is_none() {
            std::thread::spawn(decode);
        }
        DONE
    }
}

/// The memory goes with the process.
#[unsafe(no_mangle)]
pub extern "system" fn AcpHalReleaseShapeContexts() {}

interface!(HARDWARE, { 0x0 => connect, 0x8 => disconnect, 0x10 => submit, 0x28 => release });

/// # Safety
/// `out` is the game's variable.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn AcpHalCreate(out: *mut *const Object) -> Code {
    // SAFETY: as the caller says.
    unsafe { out.write(&raw const HARDWARE) };
    DONE
}

extern "system" fn connect(_: *const Object, _command_count: u32, _message_count: u32) -> Code {
    DONE
}

extern "system" fn disconnect(_: *const Object) -> Code {
    DONE
}

/// The game asks once, at the start, to hear of some of the hardware's messages. It asks for
/// none of them, so none are made.
const TELL_ME_OF: u32 = 2;
/// The words of the first two: which stream. Of the third: which, and how many blocks.
const BEGIN: u32 = 5;
const END: u32 = 7;
const SAMPLES_ARE_TAKEN: u32 = 0x12;

/// The hardware can wait for a frame of the mixer; the game always says at once.
unsafe extern "system" fn submit(_: *const Object, command: u32, _name: u32, _from_frame: u32, words: *const [u32; 2], _: u32) -> Code {
    let mut streams = streams();
    let Some(streams) = streams.as_mut().filter(|_| command != TELL_ME_OF) else { return DONE };
    // SAFETY: the game's words; only the third command has two.
    let index = unsafe { words.cast::<u32>().read() } as usize;
    match command {
        BEGIN => streams.begin(index),
        END => streams.running.retain(|running| *running != index),
        SAMPLES_ARE_TAKEN => {
            // SAFETY: as above.
            let blocks = unsafe { (*words)[1] };
            streams.records.get(index).inspect(|record| record.take(blocks));
        }
        _ => refuse("IAcpHal::SubmitCommand", format_args!("a command {command:#x}")),
    }
    THERE_IS_WORK.notify_one();
    DONE
}

extern "system" fn release(_: *const Object) -> u32 {
    0
}
