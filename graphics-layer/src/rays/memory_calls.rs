//! The game's functions for the memory of ray structures, heard beside the game's own code: one
//! sets a block aside (size in, address out), one gives memory back (address in), and one ends
//! the structures the game let go of, a list of them at a time. The last is the only word of a
//! structure that lies inside a loaded asset: its memory goes with the asset, not through the
//! second.
//! The memory stays the game's; the layer only learns which addresses may name a structure
//! and when a name ends.
//!
//! All are found by discovery under the names below. They are no part of sga and nothing the
//! description knows calls them: each is found by its shape alone, which in the one build
//! that exists fits exactly one function. Read there: the first passes the size on with one
//! flag and stops where no memory came; the second asks the arena of structures whether it
//! holds the address and gives it to the arena or to the heap, and does nothing for null; the
//! third goes over the entries of the list of its number, each with the address a structure was
//! built at and the one it was compacted to, and gives back what is no asset's.
//!
//! There are two such lists. The game fills one, then ends the other, which it filled the time
//! before. In between it may use an asset again whose record waits in a list: the new record
//! has the structure made live at the same address, and the older record's end must not take
//! that name away. So the names of the list just filled are noted, and end only as noted.
use super::live::BuilderCalls;
use crate::resources::places::{Fields, PlacesError, read_at};
use crate::takeover::Seam;
use std::sync::{Mutex, OnceLock, PoisonError};

pub const SET_ASIDE: &str = "ray_memory_set_aside";
pub const GIVE_BACK: &str = "ray_memory_give_back";
pub const END: &str = "ray_structures_end";

type SetAside = unsafe extern "system" fn(byte_count: u64) -> u64;
type GiveBack = unsafe extern "system" fn(address: u64) -> u64;
type End = unsafe extern "system" fn(list: u32);

/// Where the game keeps its lists of the structures it let go of.
#[derive(Clone, Copy, Debug)]
pub struct PlacesOfTheEnded {
    /// From the start of the image.
    lists: usize,
    list_byte_count_power: u32,
    list_count: usize,
    list_entries: usize,
    entry_byte_count: usize,
    /// In an entry: the address a structure was built at, and the one it was compacted to.
    addresses: [usize; 2],
}

impl PlacesOfTheEnded {
    pub fn of(field: impl Fn(&'static str) -> Option<i64>) -> Result<Self, PlacesError> {
        let fields = Fields(field);
        Ok(Self {
            lists: fields.place("ended_structures_lists")?,
            list_byte_count_power: fields.number("ended_structures_list_byte_count_power")?,
            list_count: fields.place("ended_structures_list_count")?,
            list_entries: fields.place("ended_structures_list_entries")?,
            entry_byte_count: fields.number("ended_structure_byte_count")?,
            addresses: [
                fields.place("ended_structure_as_built")?,
                fields.place("ended_structure_compacted")?,
            ],
        })
    }

    /// The addresses of the structures in the list of number `list`.
    ///
    /// # Safety
    /// The lists stand at `self.lists` from `image_base`, and nobody changes that one now.
    unsafe fn in_the_list(&self, image_base: usize, list: u32) -> Vec<u64> {
        let list = image_base + self.lists + ((list as usize) << self.list_byte_count_power);
        // SAFETY: the caller's promise: a list has its count and its entries.
        let (count, entries): (u32, usize) = unsafe { (read_at(list, self.list_count), read_at(list, self.list_entries)) };
        let places = (0..count as usize).flat_map(|entry| self.addresses.map(|address| entry * self.entry_byte_count + address));
        // SAFETY: as above: `count` entries stand there.
        places
            .map(|place| unsafe { read_at::<u64>(entries, place) })
            .filter(|address| *address != 0)
            .collect()
    }
}

struct Heard {
    the_games_set_aside: SetAside,
    the_games_give_back: GiveBack,
    the_games_end: End,
    ended: PlacesOfTheEnded,
    image_base: usize,
    told: &'static BuilderCalls,
}

static HEARD: OnceLock<Heard> = OnceLock::new();

/// For each list, its addresses when it was last seen filled, with the numbers of their names.
static NOTED: Mutex<[Vec<(u64, u64)>; 2]> = Mutex::new([Vec::new(), Vec::new()]);

fn heard() -> &'static Heard {
    HEARD.get().expect("the seams are routed here only after this was set")
}

/// The block is told once the game has it: the address is the game's answer.
extern "system" fn set_aside(byte_count: u64) -> u64 {
    let heard = heard();
    // SAFETY: the game's own function, called with what the game passed for this call.
    let address = unsafe { (heard.the_games_set_aside)(byte_count) };
    (heard.told.memory_given)(address, byte_count);
    address
}

/// The names in the memory end before the game can hand it out again. What the game's
/// function leaves in the register of its answer is passed back as it is.
extern "system" fn give_back(address: u64) -> u64 {
    let heard = heard();
    (heard.told.memory_given_back)(address);
    // SAFETY: the game's own function, called with what the game passed for this call.
    unsafe { (heard.the_games_give_back)(address) }
}

/// The names of the list end before the game gives any of their memory back, but for those
/// given since the list was filled. The list filled just now is noted for its own end.
extern "system" fn end(list: u32) {
    let heard = heard();
    let filled_now = list ^ 1;
    // SAFETY: the places are those of the running game, which goes over this very list next and
    // has filled the other on this thread.
    let (ended, filled) = unsafe {
        (
            heard.ended.in_the_list(heard.image_base, list),
            heard.ended.in_the_list(heard.image_base, filled_now),
        )
    };
    let noted = {
        let mut all = NOTED.lock().unwrap_or_else(PoisonError::into_inner);
        all[filled_now as usize] = filled
            .into_iter()
            .map(|address| (address, (heard.told.number_of_the_name_at)(address)))
            .collect();
        std::mem::take(&mut all[list as usize])
    };
    // What the game put into the list after it was noted has no number: it goes as it stands.
    for (index, address) in ended.into_iter().enumerate() {
        let let_go_as = noted.get(index).filter(|(as_noted, _)| *as_noted == address).map(|(_, number)| *number);
        (heard.told.record_ends)(address, let_go_as);
    }
    // SAFETY: the game's own function, called with what the game passed for this call.
    unsafe { (heard.the_games_end)(list) }
}

/// The three functions of the game: set aside, give back, end.
type OfTheGame = [usize; 3];

/// False if the functions are heard already; nothing changes then.
fn hear([the_games_set_aside, the_games_give_back, the_games_end]: OfTheGame, ended: PlacesOfTheEnded, image_base: usize, told: &'static BuilderCalls) -> bool {
    // SAFETY: the callers give the addresses of functions of these three signatures.
    let heard = unsafe {
        Heard {
            the_games_set_aside: std::mem::transmute::<usize, SetAside>(the_games_set_aside),
            the_games_give_back: std::mem::transmute::<usize, GiveBack>(the_games_give_back),
            the_games_end: std::mem::transmute::<usize, End>(the_games_end),
            ended,
            image_base,
            told,
        }
    };
    HEARD.set(heard).is_ok()
}

/// Routes the seams to the code above, or none: a block heard of without its end would
/// keep the structures named in it for good.
///
/// # Safety
/// The seams are the installed seams of `SET_ASIDE`, `GIVE_BACK` and `END` in the running game,
/// whose image stands at `image_base`.
pub unsafe fn route(seams: [&Seam; 3], ended: PlacesOfTheEnded, image_base: usize, told: &'static BuilderCalls) -> bool {
    let [set_aside_seam, give_back_seam, end_seam] = seams;
    if !hear(seams.map(Seam::original), ended, image_base, told) {
        return false;
    }
    set_aside_seam.route_to(set_aside as extern "system" fn(u64) -> u64 as *const () as usize);
    give_back_seam.route_to(give_back as extern "system" fn(u64) -> u64 as *const () as usize);
    end_seam.route_to(end as extern "system" fn(u32) as *const () as usize);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static SAID: Mutex<Vec<String>> = Mutex::new(Vec::new());

    fn say(said: String) {
        SAID.lock().expect("not poisoned").push(said);
    }

    unsafe extern "system" fn the_games_set_aside(byte_count: u64) -> u64 {
        say(format!("the game sets {byte_count:#x} aside"));
        0x7000_0000
    }

    unsafe extern "system" fn the_games_give_back(address: u64) -> u64 {
        say(format!("the game takes {address:#x} back"));
        7
    }

    unsafe extern "system" fn the_games_end(list: u32) {
        say(format!("the game ends list {list}"));
    }

    const ENDED: PlacesOfTheEnded = PlacesOfTheEnded {
        lists: 16,
        list_byte_count_power: 4,
        list_count: 4,
        list_entries: 8,
        entry_byte_count: 0x30,
        addresses: [8, 0x10],
    };

    const TOLD: BuilderCalls = BuilderCalls {
        memory_given: |address, byte_count| say(format!("told of {byte_count:#x} at {address:#x}")),
        memory_given_back: |address| say(format!("told that {address:#x} goes")),
        number_of_the_name_at: |address| address >> 12,
        record_ends: |address, let_go_as| say(format!("told that a record of {address:#x} ends, let go as {let_go_as:?}")),
        ..crate::rays::live::BUILDER_CALLS
    };

    #[test]
    fn a_block_and_its_end_are_told_and_so_is_every_structure_of_a_list_before_the_game_ends_it() {
        static TOLD_FOR_GOOD: BuilderCalls = TOLD;
        let functions = [
            the_games_set_aside as *const () as usize,
            the_games_give_back as *const () as usize,
            the_games_end as *const () as usize,
        ];
        // Two structures: one compacted, one inside an asset that never was.
        let mut entries = [0u64; 12];
        entries[1..3].copy_from_slice(&[0x1000, 0x2000]);
        entries[6 + 1] = 0x3000;
        // The image: 16 bytes, an empty list, and the list of number 1.
        let image = [0, 0, 0, 0, 2 << 32, entries.as_ptr() as u64];
        assert!(hear(functions, ENDED, image.as_ptr() as usize, &TOLD_FOR_GOOD));
        assert_eq!(set_aside(0x100), 0x7000_0000);
        assert_eq!(give_back(0x7000_0000), 7, "the game's answer is passed back");
        end(0);
        end(1);
        end(1);
        assert_eq!(
            *SAID.lock().expect("not poisoned"),
            [
                "the game sets 0x100 aside",
                "told of 0x100 at 0x70000000",
                "told that 0x70000000 goes",
                "the game takes 0x70000000 back",
                "the game ends list 0",
                "told that a record of 0x1000 ends, let go as Some(1)",
                "told that a record of 0x2000 ends, let go as Some(2)",
                "told that a record of 0x3000 ends, let go as Some(3)",
                "the game ends list 1",
                "told that a record of 0x1000 ends, let go as None",
                "told that a record of 0x2000 ends, let go as None",
                "told that a record of 0x3000 ends, let go as None",
                "the game ends list 1",
            ]
        );
        assert!(!hear(functions, ENDED, 0, &TOLD_FOR_GOOD), "heard once");
    }
}
