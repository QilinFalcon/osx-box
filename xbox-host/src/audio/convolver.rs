//! `chad`: the hardware that adds the echo of a room to a voice. A command is done when the call
//! that gives it returns.
//!
//! The layouts are read at the game's calls (14003b912, 1443b3920, 144e5af3d).
use super::echo::{BLOCK, Echo, Room};
use crate::refusals::refuse;
use crate::xbox_system::codes::{Code, DONE, NOT_SUPPORTED};
use std::ffi::c_void;
use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};

/// What the game wants of a filter.
#[repr(C, packed(4))]
#[derive(Clone, Copy)]
pub struct Wanted {
    kind: u32,
    options: u32,
    block: u32,
    channels: u32,
    response_length: u32,
    response: *const f32,
}

const CONVOLUTION: u32 = 1;
/// Of the options: the voice has two channels, one behind the other in a block.
const TWO_CHANNELS: u32 = 2;

/// The game compares `done` with the number of its last command, and wants no error.
#[repr(C)]
#[derive(Default)]
pub struct Status {
    given: AtomicU32,
    done: AtomicU32,
    _not_read: u32,
    error: AtomicI32,
}

pub struct Filter {
    status: Status,
    room: Room,
    echoes: Vec<Echo>,
}

#[repr(C)]
pub struct Command {
    /// At the begin and the end of the block. The game gives 1 for both.
    gains: [f32; 2],
    voice: *const [f32; BLOCK],
    out: *mut [f32; BLOCK],
}

/// # Safety
/// `connection` is the game's variable.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn XDspConnectWithMaximumStreamLimit(
    _memory: *mut c_void,
    _byte_count: u32,
    _filter_count: u32,
    _stream_count: u32,
    _: u32,
    connection: *mut u64,
) -> Code {
    // SAFETY: as the caller says.
    unsafe { connection.write(1) };
    DONE
}

#[unsafe(no_mangle)]
pub extern "system" fn XDspDisconnect(_connection: u64) -> Code {
    DONE
}

/// # Safety
/// `wanted.response` is as many values as `wanted` says.
unsafe fn filter(wanted: Wanted) -> Result<Filter, &'static str> {
    let Wanted { kind, options, block, channels, response_length, response } = wanted;
    let count = match (kind, options, channels) {
        (CONVOLUTION, 0, 1) => 1,
        (CONVOLUTION, TWO_CHANNELS, 2) => 2,
        (CONVOLUTION, ..) => return Err("a room with a response for each ear is not computed yet"),
        _ => return Err("only echoes are computed"),
    };
    if block as usize != BLOCK || response.is_null() {
        return Err("a block of another length, or no response");
    }
    // SAFETY: as the caller says.
    let room = Room::new(unsafe { std::slice::from_raw_parts(response, response_length as usize) });
    let room = room.ok_or("the response is not made of whole blocks")?;
    let echoes = (0..count).map(|_| room.echo()).collect();
    Ok(Filter { status: Status::default(), room, echoes })
}

/// # Safety
/// `wanted` is the game's description, the other two its variables.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn XDspActivate(
    _connection: u64,
    wanted: *const Wanted,
    status: *mut *const Status,
    out: *mut *mut Filter,
) -> Code {
    // SAFETY: as the caller says.
    match unsafe { filter(wanted.read()) } {
        Ok(filter) => {
            let filter = Box::into_raw(Box::new(filter));
            // SAFETY: as above.
            unsafe {
                status.write(&raw const (*filter).status);
                out.write(filter);
            }
            DONE
        }
        Err(why) => {
            refuse("XDspActivate", why);
            NOT_SUPPORTED
        }
    }
}

/// # Safety
/// `filter` came from `XDspActivate`, and the game uses neither it nor its status any more.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn XDspDeactivate(filter: *mut Filter) -> Code {
    // SAFETY: as the caller says.
    drop(unsafe { Box::from_raw(filter) });
    DONE
}

/// # Safety
/// `filter` came from `XDspActivate` and one thread uses it at a time; the command names a
/// block for each channel.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn XDspSubmitCommand(filter: *mut Filter, command: *const Command, number: *mut u32) -> Code {
    super::sound_thread::is_this_one();
    // SAFETY: as the caller says.
    let (Filter { status, room, echoes }, command) = unsafe { (&mut *filter, &*command) };
    for (channel, echo) in echoes.iter_mut().enumerate() {
        // SAFETY: as above.
        let (voice, out) = unsafe { (&*command.voice.add(channel), &mut *command.out.add(channel)) };
        room.sound(echo, voice, out, command.gains[0]);
    }
    let given = status.given.fetch_add(1, Ordering::Relaxed) + 1;
    status.error.store(DONE, Ordering::Relaxed);
    status.done.store(given, Ordering::Release);
    // SAFETY: as above.
    unsafe { number.write(given) };
    DONE
}
