//! How much of the world the game fills in, and how fast. The people and the cars are the
//! player's choice (`settings.toml`); the time for the map is not, and stands here.
use super::code_of_the_game;
use super::detours::{as_it_was, code_near_the_game, distance, lead};
use super::write;
use crate::patterns::Pattern;
use crate::settings;

/// The time for placing parts of the map, in microseconds a frame: the game divides what waits
/// by the time of the last frame and keeps the answer between 250 and 1250. In long frames that
/// is far less a second than on the console, and the map comes late.
/// `mov ecx, 1250 ; cmp eax, 1250 ; mov edi, 250 ; cmovb ecx, eax ; cmp ecx, 251 ; cmovae edi, ecx`.
const TIME_FOR_THE_MAP: &str = "B9 E2 04 00 00 3D E2 04 00 00 BF FA 00 00 00 0F 42 C8 81 F9 FB 00 00 00 0F 43 F9 89 7E 50";
const LONGER: u32 = 40;
/// Where its limits are, and what they become.
const LIMITS: [(usize, u32); 4] = [(1, 1250 * LONGER), (6, 1250 * LONGER), (11, 250 * LONGER), (20, 250 * LONGER + 1)];

/// A function that answers how dense something is, with its first instructions.
struct Density {
    begins: &'static str,
    moved_byte_count: usize,
    distance_at: Option<usize>,
}

/// Those that only multiply constants of the game: `vmovss xmm0, [constant]` and on.
const fn product(begins: &'static str) -> Density {
    Density { begins, moved_byte_count: 8, distance_at: Some(4) }
}

/// The share of the wanted people who are there, how many are wanted, and how many at the
/// places set for them.
const PEOPLE: [Density; 3] = [
    Density { begins: "48 83 EC 48 C5 F8 29 7C 24 30 C5 F8 29 74 24 20 C5 FA 10 35 BC 15 CF 06", moved_byte_count: 10, distance_at: None },
    product("C5 FA 10 05 78 09 F0 01 C5 FA 59 05 60 09 F0 01 C3"),
    product("C5 FA 10 05 3C B9 CE 06 C5 FA 59 05 28 B9 CE 06 C3"),
];
/// Driving and parked.
const CARS: [Density; 2] = [
    product("C5 FA 10 05 0C 8A 36 05 C5 FA 59 05 1C 8A 36 05 C5 FA 59 05 10 8A 36 05"),
    product("C5 FA 10 05 78 16 55 05 C5 FA 59 05 80 16 55 05 C5 FA 59 05 58 16 55 05"),
];

/// `pushfq ; sub rsp, 20h ; call the function as it was ; vmulss xmm0, xmm0, [share] ;
/// add rsp, 20h ; popfq ; ret`, and the share behind it. The callers of so small a function may
/// count on the registers it leaves alone, so nothing else is touched.
fn times(share: f32, as_it_was: usize, place: usize) -> Option<Vec<u8>> {
    const CALLED: usize = 6;
    const SHARE_NAMED: usize = CALLED + 4 + 4;
    let mut code = vec![0x9c, 0x48, 0x83, 0xec, 0x20, 0xe8];
    code.extend(distance(place + CALLED, as_it_was)?);
    code.extend([0xc5, 0xfa, 0x59, 0x05]);
    let ends = [0x48, 0x83, 0xc4, 0x20, 0x9d, 0xc3];
    code.extend(distance(place + SHARE_NAMED, place + SHARE_NAMED + 4 + ends.len())?);
    code.extend(ends);
    code.extend(share.to_le_bytes());
    Some(code)
}

/// Of what the function at `at` answers, `share` is left; the rest as for `as_it_was`.
///
/// # Safety
/// As for `as_it_was`, and no thread is in the function.
pub unsafe fn leave(at: *mut u8, moved_byte_count: usize, distance_at: Option<usize>, share: f32) -> Option<()> {
    const BYTE_COUNT: usize = 32;
    // SAFETY: as the caller says; what takes the calls keeps to the function's own ways.
    unsafe {
        let before = as_it_was(at, moved_byte_count, distance_at)?;
        lead(at, code_near_the_game(BYTE_COUNT, |place| times(share, before as usize, place))?)
    }
}

/// No thread of the game runs yet.
pub fn change() -> Result<(), String> {
    let (code_at, code) = code_of_the_game().ok_or("the world: the game's image has no code")?;
    let time = Pattern::new(TIME_FOR_THE_MAP).only_place(code).ok_or("the world: the time for the map is not found")?;
    for (place, limit) in LIMITS {
        // SAFETY: the number of an instruction found.
        if !unsafe { write(code_at.add(time + place), &limit.to_le_bytes()) } {
            return Err("the world: the time for the map cannot be written".into());
        }
    }
    let shares = PEOPLE.iter().map(|what| (what, settings::people())).chain(CARS.iter().map(|what| (what, settings::cars())));
    for (what, share) in shares.filter(|(_, share)| *share != 1.0) {
        // SAFETY: a place found in the code, with the instructions the table says.
        let left = Pattern::new(what.begins)
            .only_place(code)
            .and_then(|place| unsafe { leave(code_at.add(place), what.moved_byte_count, what.distance_at, share) });
        left.ok_or_else(|| format!("the world: a density ({}) is not as expected", what.begins))?;
    }
    if settings::draw_distance() != 1.0 {
        let store = Pattern::new(DETAIL_IS_STORED).only_place(code).ok_or("the world: the store of the detail distance is not found")?;
        let after = store + DETAIL_STORE_BYTE_COUNT;
        let distance = i32::from_le_bytes(code[after - 4..after].try_into().expect("four bytes"));
        // SAFETY: inside the image, by the instruction that writes there.
        let scale = unsafe { code_at.add(after).offset(distance as isize) } as usize;
        hold_the_detail(scale, settings::draw_distance());
    }
    Ok(())
}

/// Where the game's start stores the scale of the distance its world's detail is drawn to, and again later in a run:
/// `sub rsp, 28h ; vbroadcastss xmm0, [rip+..] ; vmovups [rip+..], xmm0`, the scale first of the four.
const DETAIL_IS_STORED: &str = "48 83 EC 28 C4 E2 79 18 05 8B 1E 1D 04 C5 F8 11 05 AB 91 36 08";
const DETAIL_STORE_BYTE_COUNT: usize = 21;

/// The game's own scale times `share`, put there again whenever the game has stored its own (as WinMac and
/// HybridMac hold it, whose benchmark settings this is for). No code of the game is changed.
fn hold_the_detail(at: usize, share: f32) {
    std::thread::spawn(move || {
        let (mut own, mut wrote, mut said) = (None::<f32>, None::<f32>, 0);
        loop {
            // SAFETY: four bytes of the game's image, which stays; read and written as the bits the game stores.
            let found = f32::from_bits(unsafe { (at as *const u32).read_volatile() });
            let is_ours = wrote.is_some_and(|wrote| wrote.to_bits() == found.to_bits());
            if !is_ours && found.is_finite() && found > 0.0 {
                own = Some(found);
            }
            if let Some(want) = own.map(|own| own * share) {
                wrote = Some(want);
                if want.to_bits() != found.to_bits() {
                    // SAFETY: as above.
                    unsafe { (at as *mut u32).write_volatile(want.to_bits()) };
                    if said < 8 {
                        said += 1;
                        eprintln!("host: the world's detail distance is {want} (the game had stored {found})");
                    }
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(16));
        }
    });
}
