//! `xapu` as the game calls it.
use super::sound_thread;
use super::speech::{Answer, Command, DECODE, OPEN, Spent, Streams, Work};
use crate::refusals::refuse;
use crate::xbox_system::codes::{Code, DONE, NOT_SUPPORTED};
use bytemuck::Zeroable;
use std::ffi::c_void;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

/// Where the game puts packets, 128 of 0x280 bytes, and after them finds 256 frames of 0x1E00.
const SHARED_BYTE_COUNT: usize = 0x14000 + 256 * 0x1E00;
/// The game's one connection.
const CONNECTION: u64 = 1;

static STREAMS: Mutex<Option<Streams>> = Mutex::new(None);

fn streams() -> MutexGuard<'static, Option<Streams>> {
    STREAMS.lock().unwrap_or_else(PoisonError::into_inner)
}

fn address<T>(halves: [u32; 2]) -> *mut T {
    bytemuck::cast::<_, u64>(halves) as *mut T
}

/// # Safety
/// `shared` and `connection` are the game's variables.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn XApuConnect(_: *mut c_void, shared: *mut *mut u64, connection: *mut u64) -> Code {
    let memory = Box::leak(vec![0_u64; SHARED_BYTE_COUNT / 8].into_boxed_slice());
    *streams() = Some(Streams::new(sound_thread::is_this_one, |why| refuse("XApuEnqueueCommand", why)));
    // SAFETY: as the caller says.
    unsafe {
        shared.write(memory.as_mut_ptr());
        connection.write(CONNECTION);
    }
    DONE
}

#[unsafe(no_mangle)]
pub extern "system" fn XApuDisconnect(_connection: u64) -> Code {
    *streams() = None;
    DONE
}

/// # Safety
/// `command` is whole, and names a packet and room for its frame in the shared memory, which is
/// never given back.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn XApuEnqueueCommand(_connection: u64, command: *const Command, _: u32) -> Code {
    sound_thread::is_this_one();
    // The record of `OPEN` ends after its channels; what is past it is not read.
    let mut whole = Command::zeroed();
    // SAFETY: as the caller says.
    let (packet, out) = unsafe {
        let kind = command.cast::<u32>().read();
        let byte_count = match kind {
            DECODE => size_of::<Command>(),
            OPEN => std::mem::offset_of!(Command, frame_count),
            _ => 2 * size_of::<u32>(),
        };
        std::ptr::copy_nonoverlapping(command.cast::<u8>(), (&raw mut whole).cast(), byte_count);
        match kind {
            DECODE => (
                std::slice::from_raw_parts(address::<u8>(whole.packet), whole.packet_byte_count as usize),
                std::slice::from_raw_parts_mut(address::<f32>(whole.out), whole.room as usize / size_of::<f32>()),
            ),
            _ => (&[][..], &mut [][..]),
        }
    };
    let is_given = streams().as_ref().is_some_and(|streams| streams.give(Work { command: whole, packet, out }));
    if is_given { DONE } else { NOT_SUPPORTED }
}

#[unsafe(no_mangle)]
pub extern "system" fn XApuGetResultCount(_connection: u64, _: u32) -> u32 {
    sound_thread::is_this_one();
    streams().as_ref().map_or(0, |streams| streams.answer_count(Instant::now()) as u32)
}

/// # Safety
/// `answer` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn XApuDequeueResult(_connection: u64, answer: *mut Answer) -> Code {
    match streams().as_ref().and_then(|streams| streams.next_answer(Instant::now())) {
        Some(next) => {
            // SAFETY: as the caller says.
            unsafe { answer.write(next) };
            DONE
        }
        None => NOT_SUPPORTED,
    }
}

/// What the packets have taken; nothing where another thread asks.
pub fn report() -> String {
    let spent = STREAMS.try_lock().ok().and_then(|streams| streams.as_ref().map(Streams::spent));
    spent.map_or_else(String::new, |spent| {
        let each = spent.all / spent.packet_count.max(1);
        let Spent { packet_count, longest, longest_wait, .. } = spent;
        format!("{packet_count} packets of speech, {each:?} each, at most {longest:?}; done at most {longest_wait:?} after the command\n")
    })
}
