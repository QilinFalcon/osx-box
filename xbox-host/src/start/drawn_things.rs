//! The game's table of the things a view draws. A frame's jobs look things up in it, and between
//! frames it is emptied. Two faults of the game show on this Mac, where threads run at other
//! times than on the console:
//! - the function that empties it reads how many jobs are under way and then empties, though a
//!   job may begin between the two, and it forgets jobs that begin while it waits;
//! - the search for a thing that is not there never ends.
//!
//! The first is done here without the gap, and waits as the game does: the last job that ends
//! while the count says that somebody waits sets the game's event. The second answers that there
//! is nothing to draw, after a wait that is WinMac's.
use super::code_of_the_game;
use super::detours::{as_it_was, lead, named_at, way_to};
use crate::patterns::Pattern;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{OnceLock, PoisonError, RwLock};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::{INFINITE, WaitForSingleObject};

/// `sub rsp, 28h ; mov eax, [jobs under way] ; test eax, eax`.
const EMPTY_IT: &str = "48 83 EC 28 8B 05 ? ? ? ? 85 C0 0F 85 ? ? ? ? 8B 0D ? ? ? ? 48 85 C9";
const JOBS_NAMED: usize = 6;
/// `mov rcx, [the event of the last job]`, where the game waits.
const EVENT_NAMED: (usize, [u8; 3]) = (0x230, [0x48, 0x8b, 0x0d]);

/// Up to `lea rax, [the pools]`.
const LOOK_UP: &str =
    "41 57 41 56 41 55 41 54 56 57 55 53 48 83 EC 28 4C 89 C6 49 89 D0 89 CF 48 85 D2 0F 84 ? ? ? ? 41 0F B6 48 30 48 8D 05";
const MOVED: usize = 6;
const POOLS_NAMED: usize = 0x29;
/// `mov r10d, [the count of groups]` and `mov rdx, [the groups]`.
const COUNT_NAMED: (usize, [u8; 3]) = (0x64, [0x44, 0x8b, 0x15]);
const GROUPS_NAMED: (usize, [u8; 3]) = (0xa7, [0x48, 0x8b, 0x15]);

/// In the count of the jobs: the one that ends last sets the event.
const EMPTIER_WAITS: u32 = 1 << 31;
/// Nothing in this place.
const EMPTY: u8 = 0x80;
/// A thing that comes late is worth this wait, about that of WinMac.
const LATE: Duration = Duration::from_micros(200);

/// 16 places: a byte for each, the low seven bits of its hash, and a name with what it leads to.
#[repr(C)]
struct Group {
    marks: [u8; 16],
    places: [[u32; 2]; 16],
}

#[repr(C)]
struct Head {
    /// A power of two.
    group_count: u32,
    thing_count: u32,
}

/// Things of one kind, side by side.
#[repr(C)]
struct Pool {
    begins: usize,
    byte_count_of_one: u32,
    _to_the_uses: [u32; 7],
    /// For each, how often its place was used anew.
    uses: *const u32,
}

const _: () = assert!(std::mem::offset_of!(Pool, uses) == 0x28);

type Look = extern "system" fn(u64, usize, usize, u64, u64, u64, u64) -> u64;

struct Table {
    head: *mut Head,
    groups: *const *mut Group,
    pools: *const *const Pool,
    jobs: *const AtomicU32,
    /// Goes back by itself when a wait has ended [image].
    last_job_ended: *const HANDLE,
    look: Look,
}

// SAFETY: places in the game's image, which stays.
unsafe impl Send for Table {}
// SAFETY: as above; the lock below keeps the emptying apart from the looks.
unsafe impl Sync for Table {}

static TABLE: OnceLock<Table> = OnceLock::new();
/// Read by those that look, written by the one that empties.
static IN_USE: RwLock<()> = RwLock::new(());

fn hash(name: u32) -> u32 {
    let mut hash = name ^ name >> 16;
    hash = hash.wrapping_mul(0x85eb_ca6b);
    hash ^= hash >> 13;
    hash = hash.wrapping_mul(0xc2b2_ae35);
    hash ^ hash >> 16
}

/// # Safety
/// `groups` are `count` groups, a power of two; other threads may write them.
unsafe fn is_there(groups: *const Group, count: u32, name: u32) -> bool {
    let hash = hash(name);
    for step in 0..count {
        // SAFETY: a group of the table.
        let group = unsafe { groups.add(((hash >> 7).wrapping_add(step) & (count - 1)) as usize) };
        let mut has_room = false;
        for index in 0..16 {
            // SAFETY: as above, read as the game does while others write.
            let mark = unsafe { (&raw const (*group).marks[index]).read_volatile() };
            // SAFETY: as above.
            if u32::from(mark) == hash & 0x7f && unsafe { (&raw const (*group).places[index][0]).read_volatile() } == name {
                return true;
            }
            has_room |= mark == EMPTY;
        }
        if has_room {
            return false;
        }
    }
    false
}

impl Table {
    /// The name the game's own search makes of a thing.
    ///
    /// # Safety
    /// `thing` is one of the game's, or 0.
    unsafe fn name(&self, thing: usize) -> Option<u32> {
        const NO_THING: u32 = 0x1_ffff;
        if thing == 0 {
            return Some(NO_THING);
        }
        // SAFETY: as the caller says; the fields are those the game's search reads.
        unsafe {
            let kind = (thing as *const u8).add(0x30).read_volatile();
            let pool = self.pools.add(kind.into()).read_volatile().as_ref()?;
            let index = (thing.wrapping_sub(pool.begins) / (pool.byte_count_of_one as usize).max(1)) as u32 & 0x1_ffff;
            let uses = pool.uses.add(index as usize).read_volatile();
            Some((u32::from(kind) & 0x1f) << 17 | index | uses << 5 & 0xffc0_0000)
        }
    }

    fn has(&self, name: u32) -> bool {
        // SAFETY: the game's table, which nobody empties now.
        unsafe { is_there(self.groups.read_volatile(), (&raw const (*self.head).group_count).read_volatile(), name) }
    }

    /// Every place is empty.
    fn clear(&self) {
        // SAFETY: the game's table; no job is under way and nobody looks.
        unsafe {
            let groups = self.groups.read_volatile();
            for index in 0..(*self.head).group_count as usize {
                (*groups.add(index)).marks = [EMPTY; 16];
            }
            (&raw mut (*self.head).thing_count).write_volatile(0);
        }
    }

    fn jobs(&self) -> &AtomicU32 {
        // SAFETY: the word of the game that its jobs count themselves in and out of.
        unsafe { &*self.jobs }
    }

    /// The count says already that somebody waits, so a job that ends last from now on sets the
    /// event. It may be set from before as well: a job may have begun and ended while the table
    /// was emptied. So the count decides, and the event only wakes.
    fn wait_for_the_jobs(&self) {
        while self.jobs().load(Ordering::SeqCst) != EMPTIER_WAITS {
            // SAFETY: the game's event, which it makes at its start and keeps.
            if unsafe { WaitForSingleObject(self.last_job_ended.read(), INFINITE) } != WAIT_OBJECT_0 {
                crate::refusals::refuse("the table of drawn things", "its event cannot be waited for");
                return;
            }
        }
    }
}

/// One task of the game's frame, so never two at a time.
extern "system" fn empty() {
    let Some(table) = TABLE.get() else { return };
    table.jobs().fetch_or(EMPTIER_WAITS, Ordering::SeqCst);
    table.wait_for_the_jobs();
    let nobody_looks = IN_USE.write().unwrap_or_else(PoisonError::into_inner);
    table.clear();
    drop(nobody_looks);
    // Jobs that have begun meanwhile stay counted.
    table.jobs().fetch_and(!EMPTIER_WAITS, Ordering::SeqCst);
}

extern "system" fn look_up(view: u64, thing: usize, drawn: usize, first: u64, second: u64, third: u64, fourth: u64) -> u64 {
    let Some(table) = TABLE.get() else { return 0 };
    let _nobody_empties = IN_USE.read().unwrap_or_else(PoisonError::into_inner);
    // SAFETY: the game's thing.
    if let Some(name) = unsafe { table.name(thing) } {
        let begun = Instant::now();
        while !table.has(name) {
            if begun.elapsed() > LATE {
                crate::refusals::refuse("the table of drawn things", "a thing that is not in it is not drawn");
                return 0;
            }
            std::thread::yield_now();
        }
    }
    (table.look)(view, thing, drawn, first, second, third, fourth)
}

/// No thread of the game runs yet.
pub fn change() -> Result<(), String> {
    let (code_at, code) = code_of_the_game().ok_or("the table of drawn things: no code")?;
    let find = |what: &str| Pattern::new(what).only_place(code).ok_or("the table of drawn things: its functions are not found");
    let (empties, looks) = (find(EMPTY_IT)?, find(LOOK_UP)?);
    for (function, (place, instruction)) in [(looks, COUNT_NAMED), (looks, GROUPS_NAMED), (empties, EVENT_NAMED)] {
        if code[function + place - 3..function + place] != instruction {
            return Err("the table of drawn things: its functions are not as expected".into());
        }
    }
    // SAFETY: places in the two functions, whose instructions were compared; the detours go in
    // before any thread of the game runs.
    unsafe {
        let named = |place: usize| named_at(code_at.add(place));
        let look = as_it_was(code_at.add(looks), MOVED, None).ok_or("the table of drawn things: no memory near the game")?;
        let table = Table {
            head: named(looks + COUNT_NAMED.0) as *mut Head,
            groups: named(looks + GROUPS_NAMED.0) as *const *mut Group,
            pools: named(looks + POOLS_NAMED) as *const *const Pool,
            jobs: named(empties + JOBS_NAMED) as *const AtomicU32,
            last_job_ended: named(empties + EVENT_NAMED.0) as *const HANDLE,
            look: std::mem::transmute::<*mut u8, Look>(look),
        };
        let _ = TABLE.set(table);
        let ways = [(empties, empty as *const c_void), (looks, look_up as *const c_void)];
        ways.into_iter().try_for_each(|(place, function)| lead(code_at.add(place), way_to(function)?))
    }
    .ok_or("the table of drawn things: its functions cannot be led to the host".into())
}
