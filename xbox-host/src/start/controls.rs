//! The game's functions the controls stand in for: what the player looked, the view, and the
//! map, of which only is noted that it goes on.
use super::detours::{as_it_was, code_near_the_game, lead, way_to};
use super::{headers, image_of_the_game, jump_to};
use crate::input::places;
use crate::input::{bindings::Bindings, watching};
use crate::settings;
use std::ffi::c_void;
use std::sync::OnceLock;
use std::sync::atomic::AtomicU32;

type Look = extern "system" fn(block: *mut u8, kind: u32) -> usize;
type MakeTheView = extern "system" fn(view: *mut c_void, frame: *mut u8) -> usize;

static LOOK: OnceLock<Look> = OnceLock::new();
static MAKE_THE_VIEW: OnceLock<MakeTheView> = OnceLock::new();
/// Counts the frames of the map.
static MAP_WENT_ON: AtomicU32 = AtomicU32::new(0);

/// In the block of a camera: the turn, what it is multiplied by, and that the player looked.
const TURN: usize = 0;
const SPEEDS: usize = 0x30;
const HOW_FAR: usize = 0x8c;
const WHEN: usize = 0x90;
const HAS_LOOKED: usize = 0x94;
/// In a frame of the camera: the angle of the view, in degrees.
const ANGLE: usize = 0x50;

extern "system" fn look(block: *mut u8, kind: u32) -> usize {
    let Some(of_the_game) = LOOK.get() else { return 0 };
    let answer = of_the_game(block, kind);
    let turn = watching::turn_for(block as u64);
    if turn == [0.0; 2] {
        return answer;
    }
    // SAFETY: the block the game has just filled, and its clock.
    unsafe {
        let speeds = block.add(SPEEDS).cast::<[f32; 2]>().read_unaligned();
        let speeds = speeds.map(|speed| if (0.02..=2.0).contains(&speed) { speed } else { 1.0 });
        let place = block.add(TURN).cast::<[f32; 2]>();
        let before = place.read_unaligned().map(|angle| if angle.is_finite() { angle } else { 0.0 });
        place.write_unaligned([0, 1].map(|axis| before[axis] + turn[axis] * speeds[axis]));
        block.add(HOW_FAR).cast::<f32>().write_unaligned(1.0);
        let clock = image_of_the_game().add(places::CLOCK as usize).cast::<u32>().read_unaligned();
        block.add(WHEN).cast::<u32>().write_unaligned(clock);
        block.add(HAS_LOOKED).write(1);
    }
    answer
}

extern "system" fn make_the_view(view: *mut c_void, frame: *mut u8) -> usize {
    let Some(of_the_game) = MAKE_THE_VIEW.get() else { return 0 };
    if !frame.is_null() {
        // SAFETY: the caller's own copy of the frame, made for this call.
        unsafe {
            let angle = frame.add(ANGLE).cast::<f32>();
            angle.write_unaligned(watching::narrowed(angle.read_unaligned()));
        }
    }
    of_the_game(view, frame)
}

/// `push rax ; mov rax, counter ; inc dword [rax] ; pop rax`, and on to the game's function:
/// nothing it was called with is touched.
fn counts_and_goes_on(counter: &'static AtomicU32, function: u64) -> Vec<u8> {
    let mut code = vec![0x50, 0x48, 0xb8];
    code.extend((counter.as_ptr() as u64).to_le_bytes());
    code.extend([0xff, 0x00, 0x58]);
    code.extend(jump_to(function));
    code
}

/// Leads the function at `at` to what `stand_in` makes, which is given the function as it was.
///
/// # Safety
/// No thread is in the function, whose first instructions are `begins`; they neither jump nor
/// name an address.
pub unsafe fn take(at: *mut u8, begins: &[u8], stand_in: impl FnOnce(*mut u8) -> Option<*mut u8>) -> Option<()> {
    // SAFETY: as the caller says.
    unsafe { lead(at, stand_in(as_it_was(at, begins.len(), None)?)?) }
}

/// # Safety
/// The three functions are those of `places`, and no thread is in them.
pub unsafe fn take_all([looks, makes_the_view, map_goes_on]: [*mut u8; 3]) -> Option<()> {
    // SAFETY: as the caller says; each function as it was gets the arguments its callers give.
    unsafe {
        take(looks, places::LOOK.begins, |before| {
            let _ = LOOK.set(std::mem::transmute::<*mut u8, Look>(before));
            way_to(look as *const c_void)
        })?;
        take(makes_the_view, places::MAKE_THE_VIEW.begins, |before| {
            let _ = MAKE_THE_VIEW.set(std::mem::transmute::<*mut u8, MakeTheView>(before));
            way_to(make_the_view as *const c_void)
        })?;
        take(map_goes_on, places::MAP_GOES_ON.begins, |before| {
            let code = counts_and_goes_on(&MAP_WENT_ON, before as u64);
            code_near_the_game(code.len(), |_| Some(code))
        })
    }
}

pub fn is_the_known_build() -> bool {
    // SAFETY: the headers of the loaded image.
    let (time_stamp, byte_count) = unsafe {
        let headers = headers(image_of_the_game());
        ((*headers).FileHeader.TimeDateStamp, (*headers).OptionalHeader.SizeOfImage)
    };
    (time_stamp, byte_count) == (places::TIME_STAMP, places::IMAGE_BYTE_COUNT)
}

/// No thread of the game runs yet.
pub fn change() -> Result<(), String> {
    let text = settings::controls().map_err(|why| format!("controls.toml: {why}"))?.unwrap_or_default();
    watching::steer_with(Bindings::of(&text).map_err(|why| format!("controls.toml: {why}"))?);
    if !is_the_known_build() {
        eprintln!("host: not the build whose places are known: the keys act as on foot, the mouse is a stick");
        return Ok(());
    }
    let image = image_of_the_game();
    let functions = [places::LOOK, places::MAKE_THE_VIEW, places::MAP_GOES_ON];
    // SAFETY: places in the image of the one known build, whose instructions are looked at
    // before anything is written; no thread of the game runs.
    let taken = unsafe {
        functions
            .iter()
            .all(|function| std::slice::from_raw_parts(image.add(function.at), function.begins.len()) == function.begins)
            .then(|| take_all(functions.map(|function| image.add(function.at))))
            .flatten()
    };
    taken.ok_or("the controls: a function of the game is not as expected")?;
    watching::know_the_game(image as u64, &MAP_WENT_ON);
    Ok(())
}

/// For the trial program, which has functions of its own that begin like the game's: the three
/// above, one that answers a density, of which `share` is left, and one that finds a class.
/// Answered is what counts the frames of the map.
///
/// # Safety
/// `functions` are five functions of the program.
#[cfg(feature = "without-the-layer")]
#[unsafe(no_mangle)]
pub unsafe extern "system" fn TakeFunctionsOfTheTrial(functions: *const [*mut u8; 5], share: f32) -> *const AtomicU32 {
    // SAFETY: as the caller says.
    let taken = unsafe {
        let [looks, makes_the_view, map_goes_on, density, finds_a_class] = functions.read();
        take_all([looks, makes_the_view, map_goes_on])
            .and_then(|()| super::world::leave(density, 8, Some(4), share))
            .and_then(|()| super::prompts::lead_the_classes(finds_a_class))
    };
    taken.map_or(std::ptr::null(), |()| &raw const MAP_WENT_ON)
}
