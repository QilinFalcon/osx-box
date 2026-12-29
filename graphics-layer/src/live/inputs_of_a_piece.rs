//! Gathers what a draw or a dispatch reads, for a request of the frame book
//! (`crate::frame_book::inputs`): what is bound for its program, the first bytes of the
//! game's memory it names, and what the layer's heap of views holds in its tables. Called
//! by who records, only while a request is on. Reads only.
//!
//! Memory of the game is read by the CPU where the system says it can be read, and nowhere
//! else: an address of the game's GPU is the address of the bytes in the process.
use crate::frame_book::inputs::{self, Argument, BYTES_OF_A_ROOT_BUFFER, BytesRead, Inputs};
use crate::pass::bound::{BoundArgument, BoundArguments, PipelineObject};

#[cfg(windows)]
use super::process_images::range_is_readable;

/// Without the game there is no memory of it to read.
#[cfg(not(windows))]
fn range_is_readable(_start: usize, _byte_count: usize) -> bool {
    false
}

fn read(address: u64, byte_count: usize) -> BytesRead {
    let start = address as usize;
    (byte_count != 0 && start.checked_add(byte_count).is_some() && range_is_readable(start, byte_count)).then(|| {
        // SAFETY: the system has just read every page of the range without a fault. The
        // game may write the bytes meanwhile, which a copy of bytes bears.
        unsafe { std::slice::from_raw_parts(start as *const u8, byte_count) }.to_vec()
    })
}

fn argument_of(bound: &BoundArgument) -> Argument {
    match bound {
        BoundArgument::Constants(words) => Argument::Constants(words.clone()),
        BoundArgument::Buffer(address) => Argument::RootBuffer {
            address: *address,
            bytes: read(*address, BYTES_OF_A_ROOT_BUFFER),
        },
        BoundArgument::Table(word) => Argument::Table {
            word: *word,
            table: super::heap_of_views::said_of_the_table(*word, &read),
        },
    }
}

/// The piece `piece` ("draw" or "dispatch") was recorded at the recorder's word `place`
/// with `pipeline` and `arguments`: said where the request asks for it.
pub(super) fn recorded(place: u64, piece: &'static str, pipeline: PipelineObject, arguments: &BoundArguments) {
    let Some(place) = inputs::wants(place) else {
        return;
    };
    inputs::say(&Inputs {
        place,
        piece,
        pipeline: pipeline.0,
        arguments: arguments
            .iter()
            .map(|(parameter, bound)| (parameter.0, argument_of(bound)))
            .collect(),
    });
}

/// The line of a dispatch in `crate::frame_book::uses`. `written`: of each of its tables, in their
/// order, the places a program writes through.
pub(super) fn uses_of_a_dispatch(list: u64, place: u64, pipeline: PipelineObject, arguments: &BoundArguments, waits: bool, written: &[Vec<u32>]) {
    use crate::frame_book::inputs::{Shows, Table};
    let mut text = String::new();
    let mut written = written.iter();
    for (parameter, bound) in arguments.iter() {
        match bound {
            BoundArgument::Constants(_) => {}
            BoundArgument::Buffer(address) => text.push_str(&format!(" p{}={address:#x}", parameter.0)),
            BoundArgument::Table(word) => {
                let written = written.next();
                let Table::Slots { slots, .. } = super::heap_of_views::said_of_the_table(*word, &|_, _| None) else {
                    continue;
                };
                for slot in slots {
                    if let Shows::Buffer {
                        address_of_the_game,
                        byte_count,
                        is_typed,
                        ..
                    } = slot.shows
                    {
                        let typed = if is_typed { "typed" } else { "" };
                        let written = if written.is_some_and(|places| places.contains(&slot.place_in_the_table)) { "written" } else { "" };
                        text.push_str(&format!(" p{}.{}={address_of_the_game:#x}+{byte_count}{typed}{written}", parameter.0, slot.place_in_the_table));
                    }
                }
            }
        }
    }
    let place = crate::frame_book::name_of_the_place(place);
    crate::frame_book::uses::say(format_args!("dispatch {}list {list:#x} {place} pipeline {:#x}{text}", if waits { "waits " } else { "" }, pipeline.0));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_bytes_and_bytes_past_the_end_of_all_addresses_are_not_read() {
        assert_eq!(read(0x1000, 0), None);
        assert_eq!(read(u64::MAX - 4, 64), None);
    }
}
