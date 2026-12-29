//! Where the game asks for its prompts. When it opens the movie of the prompts a redrawn copy is
//! made, and who asks for that movie by its name is given the copy's address. And the copy's
//! pictures ask for the class of the look that holds now. The places are WinMac's.
//! Nothing here stops the start: without it the game shows its own pictures.
use super::controls::{is_the_known_build, take};
use super::detours::way_to;
use super::{code_of_the_game, image_of_the_game, write};
use crate::input::{places, watching};
use crate::prompts::icons::{Drawer, Refused};
use crate::prompts::letters::Letters;
use crate::prompts::live::{CURRENT, marker};
use crate::prompts::look::Look;
use std::collections::BTreeMap;
use std::ffi::{CStr, CString, c_char, c_void};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

/// Of the menus: the address of a block, whose lowest two bits say something else. The text
/// begins behind its first 12 bytes and ends in 0.
type Text = usize;
type AddressOfAMovie = extern "system" fn(this: *mut c_void, answer: *mut Text, asked: *const Asked);
type GiveAText = extern "system" fn(*mut Text, *const c_char);
type FindAClass = extern "system" fn(machine: usize, domain: usize, answer: *mut c_void, name: *const u8, byte_count: u32);

/// Who asks for a movie, and its name.
#[repr(C)]
#[derive(Clone, Copy)]
struct Asked {
    why: u32,
    name: Text,
}

/// A movie of the store is opened, by the address the store has given it.
const OPENED: u32 = 0;
/// For these two the game's function asks the store for the movie of that name.
const ASKED_BY_NAME: [u32; 2] = [1, 3];

struct Prompts {
    address_of_a_movie: AddressOfAMovie,
    give_a_text: GiveAText,
    drawer: Drawer,
}

static PROMPTS: OnceLock<Prompts> = OnceLock::new();
static FIND_A_CLASS: OnceLock<FindAClass> = OnceLock::new();

/// A movie of the prompts and its copy, which stays: the game may have its address.
struct Redrawn {
    original: Vec<u8>,
    copy: &'static [u8],
}

#[derive(Default)]
struct Kept {
    /// How many movies the game has opened, and whether what became of the prompts was said.
    opened_count: u32,
    is_said: bool,
    redrawn: Vec<Redrawn>,
    /// By the place the store names for the original. It names that for as long as it has the
    /// movie, but the bytes are there only while the movie is opened.
    by_place: BTreeMap<InMemory, &'static [u8]>,
}

static KEPT: Mutex<Kept> = Mutex::new(Kept { opened_count: 0, is_said: false, redrawn: Vec::new(), by_place: BTreeMap::new() });

/// # Safety
/// A string of the game's that its holder keeps meanwhile.
unsafe fn read(text: Text) -> Option<String> {
    const FLAGS: usize = 3;
    const BEGINS: usize = 12;
    let block = text & !FLAGS;
    // SAFETY: as the caller says; it ends in 0.
    (block != 0).then(|| unsafe { CStr::from_ptr((block + BEGINS) as *const c_char) }.to_str().ok().map(str::to_owned))?
}

/// `memory:$<address>,<length>,<1 where the game frees it in the end>:<name>`, which is how the
/// game names what lies in its memory.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct InMemory {
    at: usize,
    byte_count: usize,
    name: String,
}

impl InMemory {
    fn read(address: &str) -> Option<Self> {
        let (place, name) = address.strip_prefix("memory:$")?.split_once(':')?;
        let mut parts = place.split(',');
        let (at, byte_count) = (usize::from_str_radix(parts.next()?, 16).ok()?, parts.next()?.parse().ok()?);
        (at != 0 && byte_count != 0).then(|| Self { at, byte_count, name: name.to_owned() })
    }
}

fn kept() -> MutexGuard<'static, Kept> {
    KEPT.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Prompts {
    fn copy_of(&self, movie: &[u8]) -> Option<&'static [u8]> {
        if let Some(known) = kept().redrawn.iter().find(|known| known.original == movie) {
            return Some(known.copy);
        }
        let copy: &'static [u8] = match self.drawer.redraw(movie) {
            Ok(copy) => copy.leak(),
            Err(Refused::AnotherMovie) => return None,
            Err(why) => {
                if !std::mem::replace(&mut kept().is_said, true) {
                    eprintln!("host: the prompts stay the Xbox's: {why}");
                }
                return None;
            }
        };
        eprintln!("host: the prompts are redrawn, {} bytes of {}", copy.len(), movie.len());
        let mut kept = kept();
        kept.is_said = true;
        kept.redrawn.push(Redrawn { original: movie.to_vec(), copy });
        Some(copy)
    }

    fn see_opened(&self, place: InMemory) {
        kept().opened_count += 1;
        // SAFETY: the game opens the movie that lies there now.
        let movie = unsafe { std::slice::from_raw_parts(place.at as *const u8, place.byte_count) };
        match self.copy_of(movie) {
            Some(copy) => kept().by_place.insert(place, copy),
            None => kept().by_place.remove(&place),
        };
    }

    fn answer(&self, answer: *mut Text, place: &InMemory, name: Text) -> Option<()> {
        let copy = *kept().by_place.get(place)?;
        // SAFETY: the caller's.
        let name = unsafe { read(name) }?;
        // The game never frees it. It has another name than the original: with the same one
        // WinMac's screen stayed black, as if the game took the original it had read before.
        let address = CString::new(format!("memory:${:016X},{},0:host:{name}", copy.as_ptr().addr(), copy.len())).ok()?;
        (self.give_a_text)(answer, address.as_ptr());
        Some(())
    }
}

extern "system" fn address_of_a_movie(this: *mut c_void, answer: *mut Text, asked: *const Asked) {
    let Some(prompts) = PROMPTS.get() else { return };
    (prompts.address_of_a_movie)(this, answer, asked);
    // SAFETY: the caller's question, and what the game's function has just answered.
    let (asked, address) = unsafe { (asked.read(), read(answer.read())) };
    match address.as_deref().and_then(InMemory::read) {
        Some(place) if asked.why == OPENED => prompts.see_opened(place),
        Some(place) if ASKED_BY_NAME.contains(&asked.why) => _ = prompts.answer(answer, &place, asked.name),
        _ => {}
    }
}

extern "system" fn find_a_class(machine: usize, domain: usize, answer: *mut c_void, name: *const u8, byte_count: u32) {
    let Some(of_the_game) = FIND_A_CLASS.get() else { return };
    // SAFETY: the caller's name.
    let asks_for_the_look = byte_count as usize == CURRENT.len() && unsafe { std::slice::from_raw_parts(name, CURRENT.len()) } == CURRENT;
    if asks_for_the_look {
        let marker = marker(Look::now());
        return of_the_game(machine, domain, answer, marker.as_ptr(), marker.len() as u32);
    }
    of_the_game(machine, domain, answer, name, byte_count);
}

/// # Safety
/// The function that finds a class, which begins as `places` says, and no thread is in it.
pub unsafe fn lead_the_classes(find: *mut u8) -> Option<()> {
    // SAFETY: as the caller says; the function as it was gets the arguments its callers give.
    unsafe {
        take(find, places::FIND_A_CLASS.begins, |before| {
            let _ = FIND_A_CLASS.set(std::mem::transmute::<*mut u8, FindAClass>(before));
            way_to(find_a_class as *const c_void)
        })
    }
}

/// Places that are not as expected are left as they are.
fn lead_here() -> Result<(), String> {
    let letters = Letters::read().map_err(|why| format!("the Mac's letters: {why}"))?;
    let drawer = Drawer::with(&watching::bindings(), letters);
    let image = image_of_the_game();
    let (code, bytes) = code_of_the_game().ok_or("the game has no code")?;
    let is_code = |at: usize| (code as usize..code as usize + bytes.len()).contains(&at);
    let slot = image.wrapping_add(places::ADDRESS_OF_A_MOVIE as usize);
    // SAFETY: places in the image of the known build; no thread of the game runs.
    unsafe {
        let function = slot.cast::<usize>().read_unaligned();
        let (find, begins) = (image.add(places::FIND_A_CLASS.at), places::FIND_A_CLASS.begins);
        let give = image.add(places::GIVE_A_TEXT);
        if !is_code(function) || !is_code(give as usize) || std::slice::from_raw_parts(find, begins.len()) != begins {
            return Err("a function of the game is not as expected".into());
        }
        let here = way_to(address_of_a_movie as *const c_void).ok_or("no memory near the game's code")?;
        let _ = PROMPTS.set(Prompts {
            address_of_a_movie: std::mem::transmute::<usize, AddressOfAMovie>(function),
            give_a_text: std::mem::transmute::<*mut u8, GiveAText>(give),
            drawer,
        });
        // First the classes: without them a picture would not know its look.
        lead_the_classes(find).ok_or("a function cannot be led here")?;
        write(slot, &(here as usize).to_le_bytes()).then_some(()).ok_or("the place cannot be written")?;
    }
    Ok(())
}

/// At the end of a run in which nothing was said of the prompts.
pub fn say_if_never_seen() {
    // Where the process stops anywhere, a thread may hold it for good.
    let Ok(mut kept) = KEPT.try_lock() else { return };
    if PROMPTS.get().is_some() && !std::mem::replace(&mut kept.is_said, true) {
        eprintln!("host: the prompts stayed the Xbox's: none of the {} movies the game opened has their pictures", kept.opened_count);
    }
}

/// No thread of the game runs yet. The controls know their bindings.
pub fn change() {
    let done = if is_the_known_build() { lead_here() } else { Err("not the build whose places are known".into()) };
    if let Err(why) = done {
        eprintln!("host: the prompts stay the Xbox's: {why}");
    }
}
