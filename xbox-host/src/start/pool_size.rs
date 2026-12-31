//! How large the game makes its pool of physical pages. Its function at +0x2479690 sets the sizes of its memory
//! by the console: the pool is 0x185C00000 bytes (6,236 MiB) on the Series X and 0xF8900000 (3,977 MiB) on the
//! Series S, two constants in its code. On the console the targets the GPU draws into lie in that pool. Here the
//! layer makes them in memory of the GPU's own and tells the game they take 64 KiB each, so the room they had in
//! the pool is free, and the pool is the GPU's whole from its first use: `HOST_POOL_LESS_MIB` takes that many
//! MiB off both sizes, so that the game has as much for everything else as on the console and the Mac keeps the
//! rest.
use super::{image_of_the_game, write};

/// `movabs r11, 185C00000h` and `mov r9d, 0F8900000h`.
const OF_THE_LARGER: usize = 0x247_9690 + 0x2C;
const OF_THE_SMALLER: usize = 0x247_9690 + 0x43;
const LARGER_AS_BUILT: [u8; 10] = [0x49, 0xBB, 0x00, 0x00, 0xC0, 0x85, 0x01, 0x00, 0x00, 0x00];
const SMALLER_AS_BUILT: [u8; 6] = [0x41, 0xB9, 0x00, 0x00, 0x90, 0xF8];
/// The pool is never made smaller than by this: a mistaken number does not leave the game without pages.
const MOST_TAKEN_OFF: u64 = 1024;

/// The pool the game lays its targets of a frame out in (+0x1D488A0): 0x2C60 pages of 64 KiB (710 MiB) on the
/// Series X and 0x1290 (297 MiB) on the Series S, `mov esi, 2C60h` and `mov eax, 1290h`. With targets told to
/// take 64 KiB each, the layout needs a page for each and the real bytes only of what the CPU reads.
/// `HOST_TARGET_POOL_MIB` makes the pool that large on both consoles; the game stops where a frame needs more.
const PAGES_OF_THE_SMALLER: usize = 0x1D4_88A0 + 0xC;
const PAGES_OF_THE_LARGER: usize = 0x1D4_88A0 + 0x11;
const PAGES_SMALLER_AS_BUILT: [u8; 5] = [0xB8, 0x90, 0x12, 0x00, 0x00];
const PAGES_LARGER_AS_BUILT: [u8; 5] = [0xBE, 0x60, 0x2C, 0x00, 0x00];

fn change_the_pool_of_targets() -> Result<(), String> {
    let Some(mib) = std::env::var("HOST_TARGET_POOL_MIB").ok().and_then(|value| value.parse::<u32>().ok()).filter(|mib| *mib != 0) else {
        return Ok(());
    };
    if !(64..=710).contains(&mib) {
        return Err(format!("HOST_TARGET_POOL_MIB is {mib}: the game's pool of targets is made 64 to 710 MiB"));
    }
    let pages = (mib * 16).to_le_bytes();
    for (place, as_built, most) in [(PAGES_OF_THE_SMALLER, PAGES_SMALLER_AS_BUILT, 0x1290), (PAGES_OF_THE_LARGER, PAGES_LARGER_AS_BUILT, 0x2C60)] {
        let mut now = as_built;
        if mib * 16 < most {
            now[1..].copy_from_slice(&pages);
        }
        // SAFETY: inside the game's image.
        let at = unsafe { image_of_the_game().add(place) };
        // SAFETY: bytes of the game's code.
        if unsafe { std::slice::from_raw_parts(at, as_built.len()) } != as_built {
            return Err("the sizes of the game's pool of targets are not where they were looked for".into());
        }
        // SAFETY: a whole instruction of a function nothing runs yet, written whole.
        if !unsafe { write(at, &now) } {
            return Err("the sizes of the game's pool of targets cannot be written".into());
        }
    }
    eprintln!("host: the game's pool of targets is at most {mib} MiB");
    Ok(())
}

/// The function of the sizes asks which console it is on by a call at its +4 (`call +0x75140`). With
/// `HOST_BUDGETS=s` that one call answers "the smaller": the game has the Series S sizes of memory (its pool of
/// pages 3,977 MiB in place of 6,236 and the budgets beside it) and is the Series X in everything else it does.
const THE_QUESTION_OF_THE_SIZES: usize = 0x247_9690 + 4;
const QUESTION_AS_BUILT: [u8; 5] = [0xE8, 0xA7, 0xBA, 0xBF, 0xFD];
/// `mov al, 1 ; nop ; nop ; nop`.
const ANSWERED_THE_SMALLER: [u8; 5] = [0xB0, 0x01, 0x90, 0x90, 0x90];

fn change_whose_sizes() -> Result<(), String> {
    if std::env::var("HOST_BUDGETS").ok().as_deref() != Some("s") {
        return Ok(());
    }
    // SAFETY: inside the game's image.
    let at = unsafe { image_of_the_game().add(THE_QUESTION_OF_THE_SIZES) };
    // SAFETY: bytes of the game's code.
    if unsafe { std::slice::from_raw_parts(at, QUESTION_AS_BUILT.len()) } != QUESTION_AS_BUILT {
        return Err("the question of the game's sizes of memory is not where it was looked for".into());
    }
    // SAFETY: a whole instruction of a function nothing runs yet, replaced by as many bytes.
    if !unsafe { write(at, &ANSWERED_THE_SMALLER) } {
        return Err("the question of the game's sizes of memory cannot be written".into());
    }
    eprintln!("host: the game has the sizes of memory of the smaller console and is the larger in all else");
    Ok(())
}

/// The pool of the Series X as built, and the budgets beside it that differ by the console: what the game may
/// stream of each of four kinds (the words at +0x98D26E0, +0x98D26E8, +0x98D26F0, and one for +0x98D2708 and
/// +0x98D2718), each an instruction of the function with its value last. The game thins a kind that is over its
/// budget and refuses a page past the pool's, so the two go together.
const POOL_AS_BUILT_MIB: u64 = 6236;
const BUDGETS_OF_THE_LARGER: [(usize, &[u8]); 4] = [
    (0x247_9690 + 0x10, &[0xB9, 0x00, 0x00, 0xF0, 0x73]),
    (0x247_9690 + 0x15, &[0xBA, 0x00, 0x00, 0x60, 0x0F]),
    (0x247_9690 + 0x20, &[0x41, 0xBA, 0x00, 0x00, 0x00, 0x04]),
    (0x247_9690 + 0x26, &[0x41, 0xB8, 0x00, 0x00, 0x80, 0x0C]),
];
/// Twice the console's: the largest budget is then 3,710 MiB, and its instruction holds 32 bits.
const MOST_POOL_MIB: u64 = 2 * POOL_AS_BUILT_MIB;
const PAGE: u64 = 64 << 10;

/// `HOST_POOL_MIB=<n>`, for a Mac with more memory than the console: the pool of the Series X is that large
/// and each budget beside it grows by the same share, so the game keeps more of what it streams and throws
/// less of it out to read it again. Only larger than the console's; the Series S sizes are left alone.
fn change_how_much_is_streamed() -> Result<(), String> {
    let asked = std::env::var("HOST_POOL_MIB").ok().and_then(|value| value.parse::<u64>().ok());
    let Some(mib) = asked.filter(|mib| *mib != 0 && *mib != POOL_AS_BUILT_MIB) else {
        return Ok(());
    };
    if !(POOL_AS_BUILT_MIB..=MOST_POOL_MIB).contains(&mib) {
        return Err(format!("HOST_POOL_MIB is {mib}: the game's pool is made {POOL_AS_BUILT_MIB} to {MOST_POOL_MIB} MiB"));
    }
    if std::env::var_os("HOST_POOL_LESS_MIB").is_some() || std::env::var("HOST_BUDGETS").is_ok_and(|said| said == "s") {
        return Err("HOST_POOL_MIB makes the pool of the Series X larger: not together with HOST_POOL_LESS_MIB or HOST_BUDGETS=s".into());
    }
    // In whole pages, as the game counts what it hands out.
    let grown = |bytes: u64| (u128::from(bytes) * u128::from(mib) / u128::from(POOL_AS_BUILT_MIB)) as u64 / PAGE * PAGE;
    let mut pool = LARGER_AS_BUILT;
    pool[2..].copy_from_slice(&grown(POOL_AS_BUILT_MIB << 20).to_le_bytes());
    let mut changed = vec![(OF_THE_LARGER, LARGER_AS_BUILT.to_vec(), pool.to_vec())];
    for (place, as_built) in BUDGETS_OF_THE_LARGER {
        let (instruction, value) = as_built.split_at(as_built.len() - 4);
        let budget = grown(u64::from(u32::from_le_bytes(value.try_into().expect("four bytes"))));
        let budget = u32::try_from(budget).map_err(|_| format!("a budget of {} MiB does not fit its instruction", budget >> 20))?;
        changed.push((place, as_built.to_vec(), [instruction, &budget.to_le_bytes()].concat()));
    }
    for (place, as_built, now) in changed {
        // SAFETY: inside the game's image.
        let at = unsafe { image_of_the_game().add(place) };
        // SAFETY: bytes of the game's code.
        if unsafe { std::slice::from_raw_parts(at, as_built.len()) } != as_built {
            return Err("the game's budgets for what it streams are not where they were looked for".into());
        }
        // SAFETY: a whole instruction of a function nothing runs yet, written whole.
        if !unsafe { write(at, &now) } {
            return Err("the game's budgets for what it streams cannot be written".into());
        }
    }
    eprintln!("host: the game's pool of physical pages is {mib} MiB and its budgets grow with it (the console's: {POOL_AS_BUILT_MIB})");
    Ok(())
}

/// No thread of the game runs yet.
pub fn change() -> Result<(), String> {
    change_the_pool_of_targets()?;
    change_whose_sizes()?;
    change_how_much_is_streamed()?;
    let less = std::env::var("HOST_POOL_LESS_MIB").ok().and_then(|value| value.parse::<u64>().ok()).unwrap_or(0);
    if less == 0 {
        return Ok(());
    }
    if less > MOST_TAKEN_OFF {
        return Err(format!("HOST_POOL_LESS_MIB is {less}: more than {MOST_TAKEN_OFF} is not taken off the game's pool"));
    }
    let (larger, smaller) = (0x1_85C0_0000u64 - (less << 20), 0xF890_0000u32 - ((less as u32) << 20));
    let mut larger_now = LARGER_AS_BUILT;
    larger_now[2..].copy_from_slice(&larger.to_le_bytes());
    let mut smaller_now = SMALLER_AS_BUILT;
    smaller_now[2..].copy_from_slice(&smaller.to_le_bytes());
    for (place, as_built, now) in [(OF_THE_LARGER, &LARGER_AS_BUILT[..], &larger_now[..]), (OF_THE_SMALLER, &SMALLER_AS_BUILT[..], &smaller_now[..])] {
        // SAFETY: inside the game's image.
        let at = unsafe { image_of_the_game().add(place) };
        // SAFETY: bytes of the game's code.
        if unsafe { std::slice::from_raw_parts(at, as_built.len()) } != as_built {
            return Err("the sizes of the game's pool of pages are not where they were looked for".into());
        }
        // SAFETY: a whole instruction of a function nothing runs yet, written whole.
        if !unsafe { write(at, now) } {
            return Err("the sizes of the game's pool of pages cannot be written".into());
        }
    }
    eprintln!("host: the game's pool of physical pages is {less} MiB smaller");
    Ok(())
}

/// What the game's own pager counts, read as the game keeps it (`0x14014C640` adds to the first and refuses a
/// request that would pass the second, setting the third): bytes of the pool handed out, the budget, whether a
/// request was ever refused since the game last cleared it, and the most that was handed out at once.
pub fn the_pager_says() -> String {
    const USED: usize = 0x98D_26D8;
    const BUDGET: usize = 0x9C3_E060;
    const STARVED: usize = 0x98D_26D0;
    const PEAK: usize = 0x75D_DB98;
    let image = image_of_the_game();
    // SAFETY: globals in the game's image, each a whole word the game writes; a torn read is only a wrong number in a report.
    let read = |at: usize| unsafe { image.add(at).cast::<u64>().read_volatile() };
    static EVER_STARVED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let starved = read(STARVED) as u8 != 0;
    let times = EVER_STARVED.fetch_add(u32::from(starved), std::sync::atomic::Ordering::Relaxed) + u32::from(starved);
    format!(
        "the game's pager: {} MiB handed out of a budget of {} MiB, the most at once {} MiB, refused now: {starved}, reports with a refusal: {times}",
        read(USED) >> 20,
        read(BUDGET) >> 20,
        read(PEAK) >> 20
    )
}
