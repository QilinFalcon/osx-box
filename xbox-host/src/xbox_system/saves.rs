//! `XGameSave`: the game's view of the user's saves (`crate::saves`). There is no cloud, so
//! what is on the disk is in step from the start.
use super::answers::{Object, give, interface, later, result_of};
use super::codes::{BUFFER_TOO_SMALL, Code, DONE, NOT_SUPPORTED, UNEXPECTED, WRONG_ARGUMENT};
use super::tasks::calls::{self, Block};
use crate::refusals::refuse;
use crate::saves::{Container, Saves, is_a_name, of_the_host_before};
use crate::settings;
use std::collections::BTreeMap;
use std::ffi::{CStr, CString, c_char, c_void};
use std::io::{self, ErrorKind};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::UNIX_EPOCH;

/// `E_GS_INVALID_CONTAINER_NAME`, `E_GS_BLOB_NOT_FOUND`.
const NO_SUCH_NAME: Code = 0x8083_0001_u32 as i32;
const NO_SUCH_BLOB: Code = 0x8083_0008_u32 as i32;

/// What the console gives each user for a game.
const ROOM_BYTE_COUNT: i64 = 256 << 20;
const PROVIDER: u64 = 1;

interface!(SAVES, refuses with NOT_SUPPORTED, "the game was not seen to call it", {
    0x18 => "XGameSaveInitializeProvider", 0x20 => open, 0x28 => opened, 0x30 => close,
    0x40 => ask_for_room, 0x48 => room, 0x58 => delete, 0x60 => deleted,
    0x68 => tell_of_container, 0x70 => list_containers, 0x80 => open_container,
    0x88 => close_container, 0x98 => list_blobs, 0xA0 => read, 0xA8 => read_later,
    0xB0 => was_read, 0xB8 => begin_update, 0xC0 => close_update, 0xC8 => write,
    0xE0 => submit, 0xE8 => submitted,
});

static OPEN: Mutex<Option<Arc<Saves>>> = Mutex::new(None);

fn saves() -> Result<Arc<Saves>, Code> {
    OPEN.lock().unwrap_or_else(PoisonError::into_inner).clone().ok_or(WRONG_ARGUMENT)
}

fn code_of(why: io::Error) -> Code {
    if why.kind() == ErrorKind::InvalidInput {
        return NO_SUCH_NAME;
    }
    refuse("a save", why);
    UNEXPECTED
}

fn open_in(folder: &Path, from: Option<&Path>) -> io::Result<Saves> {
    let is_new = !folder.exists();
    let saves = Saves::open(folder)?;
    if let Some(from) = from.filter(|_| is_new) {
        match of_the_host_before::copy(from, &saves) {
            Ok(count) => eprintln!("host: {count} saves copied from {}", from.display()),
            Err(why) => {
                // Half of them would be taken for all at the next start.
                std::fs::remove_dir_all(folder)?;
                return Err(why);
            }
        }
    }
    Ok(saves)
}

/// # Safety
/// `text` is null or ends with a zero.
unsafe fn name(text: *const c_char) -> Result<String, Code> {
    if text.is_null() {
        return Err(WRONG_ARGUMENT);
    }
    // SAFETY: as the caller says.
    unsafe { CStr::from_ptr(text) }.to_str().map(str::to_owned).map_err(|_| NO_SUCH_NAME)
}

fn code<T>(answer: Result<T, Code>) -> Code {
    answer.err().unwrap_or(DONE)
}

/// `XGameSaveInitializeProviderAsync`. There is one user; the game's name at Xbox names no folder.
///
/// # Safety
/// The game's variables, texts, functions and blocks, as Microsoft's headers say; so in all below.
unsafe extern "system" fn open(_: *const Object, _user: u64, _game: *const c_char, _syncs_later: bool, block: *mut Block) -> Code {
    let work = || {
        let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
        if open.is_none() {
            let folder = settings::saves_folder().ok_or(NOT_SUPPORTED)?;
            *open = Some(Arc::new(open_in(&folder, settings::saves_to_copy().as_deref()).map_err(code_of)?));
        }
        Ok(PROVIDER.to_le_bytes().to_vec())
    };
    // SAFETY: the game's block.
    unsafe { later(block, open as *const c_void, work) }
}

unsafe extern "system" fn opened(_: *const Object, block: *mut Block, out: *mut u64) -> Code {
    // SAFETY: the game's block and variable.
    unsafe { result_of(block, open as *const c_void, out) }
}

extern "system" fn close(_: *const Object, _provider: u64) {}

/// `XGameSaveGetRemainingQuotaAsync`.
unsafe extern "system" fn ask_for_room(_: *const Object, _provider: u64, block: *mut Block) -> Code {
    let work = || {
        let saves = saves()?;
        let mut used = 0;
        for name in saves.names().map_err(code_of)? {
            used += saves.read(&name).map_err(code_of)?.map_or(0, |(container, _)| container.byte_count());
        }
        Ok((ROOM_BYTE_COUNT - used as i64).max(0).to_le_bytes().to_vec())
    };
    // SAFETY: the game's block.
    unsafe { later(block, ask_for_room as *const c_void, work) }
}

unsafe extern "system" fn room(_: *const Object, block: *mut Block, out: *mut i64) -> Code {
    // SAFETY: the game's block and variable.
    unsafe { result_of(block, ask_for_room as *const c_void, out) }
}

/// `XGameSaveDeleteContainerAsync`.
unsafe extern "system" fn delete(_: *const Object, _provider: u64, container: *const c_char, block: *mut Block) -> Code {
    // SAFETY: the game's text and block.
    unsafe {
        match name(container) {
            Ok(name) => later(block, delete as *const c_void, move || saves()?.delete(&name).map_err(code_of).map(|()| Vec::new())),
            Err(why) => why,
        }
    }
}

unsafe extern "system" fn deleted(_: *const Object, block: *mut Block) -> Code {
    // SAFETY: the game's block.
    unsafe { calls::status(block, false) }
}

/// `XGameSaveContainerInfo`.
#[repr(C)]
struct ContainerInfo {
    name: *const c_char,
    display_name: *const c_char,
    blob_count: u32,
    byte_count: u64,
    changed_at: i64,
    needs_sync: bool,
}

type TellOfContainer = extern "system" fn(*const ContainerInfo, *mut c_void) -> bool;

fn text(text: &str) -> CString {
    CString::new(text).unwrap_or_default()
}

/// False where the game wants to hear no more, or there is no such container.
fn tell(saves: &Saves, name: &str, context: *mut c_void, heard: TellOfContainer) -> Result<bool, Code> {
    let Some((container, changed_at)) = saves.read(name).map_err(code_of)? else { return Ok(false) };
    let (name, display_name) = (text(name), text(&container.display_name));
    let info = ContainerInfo {
        name: name.as_ptr(),
        display_name: display_name.as_ptr(),
        blob_count: container.blobs.len() as u32,
        byte_count: container.byte_count() as u64,
        changed_at: changed_at.duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs() as i64),
        needs_sync: false,
    };
    Ok(heard(&info, context))
}

/// `XGameSaveGetContainerInfo`.
unsafe extern "system" fn tell_of_container(
    _: *const Object,
    _provider: u64,
    container: *const c_char,
    context: *mut c_void,
    heard: TellOfContainer,
) -> Code {
    // SAFETY: the game's text.
    code(unsafe { name(container) }.and_then(|name| tell(&*saves()?, &name, context, heard)))
}

/// `XGameSaveEnumerateContainerInfo`. A save that is damaged is named and left out, or the
/// game would see none of the others.
unsafe extern "system" fn list_containers(_: *const Object, _provider: u64, context: *mut c_void, heard: TellOfContainer) -> Code {
    code(saves().and_then(|saves| {
        for name in saves.names().map_err(code_of)? {
            if tell(&saves, &name, context, heard) == Ok(false) {
                break;
            }
        }
        Ok(())
    }))
}

/// `XGameSaveCreateContainer`. It is on the disk when the first update is.
unsafe extern "system" fn open_container(
    _: *const Object,
    _provider: u64,
    container: *const c_char,
    out: *mut *const OpenContainer,
) -> Code {
    // SAFETY: the game's text and variable.
    unsafe {
        match name(container) {
            Ok(name) if is_a_name(&name) => give(out, Box::into_raw(Box::new(OpenContainer(name)))),
            Ok(_) => NO_SUCH_NAME,
            Err(why) => why,
        }
    }
}

/// A container the game has open, by its name.
struct OpenContainer(String);

unsafe extern "system" fn close_container(_: *const Object, container: *mut OpenContainer) {
    if !container.is_null() {
        // SAFETY: `open_container` gave it, and it is closed once.
        drop(unsafe { Box::from_raw(container) });
    }
}

/// # Safety
/// `container` is null or open.
unsafe fn blobs_of(container: *const OpenContainer) -> Result<BTreeMap<String, Vec<u8>>, Code> {
    // SAFETY: as the caller says.
    let OpenContainer(name) = unsafe { container.as_ref() }.ok_or(WRONG_ARGUMENT)?;
    Ok(saves()?.read(name).map_err(code_of)?.map(|(container, _)| container.blobs).unwrap_or_default())
}

/// `XGameSaveBlobInfo`.
#[repr(C)]
struct BlobInfo {
    name: *const c_char,
    byte_count: u32,
}

/// `XGameSaveEnumerateBlobInfoByName`: those whose names begin with `begin`.
unsafe extern "system" fn list_blobs(
    _: *const Object,
    container: *const OpenContainer,
    begin: *const c_char,
    context: *mut c_void,
    heard: extern "system" fn(*const BlobInfo, *mut c_void) -> bool,
) -> Code {
    // SAFETY: the game's container and text.
    let found = unsafe { name(begin).and_then(|begin| Ok((begin, blobs_of(container)?))) };
    code(found.map(|(begin, blobs)| {
        for (name, bytes) in blobs.iter().filter(|(name, _)| name.starts_with(&begin)) {
            let name = text(name);
            if !heard(&BlobInfo { name: name.as_ptr(), byte_count: bytes.len() as u32 }, context) {
                break;
            }
        }
    }))
}

/// `XGameSaveBlob`, three words: where the name lies, how long the data is, where it lies.
const RECORD_BYTE_COUNT: usize = 24;

/// The records of the blobs, then name and data of each, with no gaps: the game counts the
/// bytes it needs itself. The places are counted from the first byte.
fn together(blobs: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut at = blobs.len() * RECORD_BYTE_COUNT;
    let (mut records, mut behind) = (Vec::new(), Vec::new());
    for (name, bytes) in blobs {
        let data_at = at + name.len() + 1;
        records.extend([at, bytes.len(), data_at].into_iter().flat_map(|word| (word as u64).to_le_bytes()));
        behind.extend([name.as_bytes(), &[0], bytes].concat());
        at = data_at + bytes.len();
    }
    records.extend(behind);
    records
}

/// Turns the places into addresses, now that the bytes lie at `buffer`.
///
/// # Safety
/// `count` records of `together` lie there.
unsafe fn settle(buffer: *mut u8, count: usize) {
    for record in 0..count {
        for word in [0, 16] {
            // SAFETY: as the caller says; the game's buffer may lie anywhere.
            unsafe {
                let place = buffer.add(record * RECORD_BYTE_COUNT + word).cast::<u64>();
                place.write_unaligned(place.read_unaligned() + buffer.addr() as u64);
            }
        }
    }
}

/// # Safety
/// `names` are `count` texts, `container` is open.
unsafe fn asked(container: *const OpenContainer, names: *const *const c_char, count: u32) -> Result<Vec<(String, Vec<u8>)>, Code> {
    if names.is_null() {
        return Err(WRONG_ARGUMENT);
    }
    // SAFETY: as the caller says.
    unsafe {
        let mut blobs = blobs_of(container)?;
        let names = std::slice::from_raw_parts(names, count as usize);
        names.iter().map(|text| name(*text).and_then(|name| blobs.remove_entry(&name).ok_or(NO_SUCH_BLOB))).collect()
    }
}

/// `XGameSaveReadBlobData`.
unsafe extern "system" fn read(
    _: *const Object,
    container: *const OpenContainer,
    names: *const *const c_char,
    count: *mut u32,
    room: usize,
    buffer: *mut u8,
) -> Code {
    if count.is_null() || buffer.is_null() {
        return WRONG_ARGUMENT;
    }
    // SAFETY: the game's texts, count and buffer.
    unsafe {
        match asked(container, names, *count) {
            Ok(blobs) => {
                let bytes = together(&blobs);
                if bytes.len() > room {
                    return BUFFER_TOO_SMALL;
                }
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), buffer, bytes.len());
                settle(buffer, blobs.len());
                count.write(blobs.len() as u32);
                DONE
            }
            Err(why) => why,
        }
    }
}

/// `XGameSaveReadBlobDataAsync`. The names are the game's only during the call.
unsafe extern "system" fn read_later(
    _: *const Object,
    container: *const OpenContainer,
    names: *const *const c_char,
    count: u32,
    block: *mut Block,
) -> Code {
    // SAFETY: the game's texts and block.
    unsafe {
        let blobs = asked(container, names, count);
        later(block, read_later as *const c_void, move || blobs.as_ref().map(|blobs| together(blobs)).map_err(|why| *why))
    }
}

/// `XGameSaveReadBlobDataResult`.
unsafe extern "system" fn was_read(_: *const Object, block: *mut Block, room: usize, buffer: *mut u8, count: *mut u32) -> Code {
    // SAFETY: the game's block, buffer and count.
    unsafe {
        match calls::result(block, (read_later as *const c_void).addr(), buffer.cast(), room) {
            Ok(0) => give(count, 0),
            Ok(_) => {
                // The first name lies behind the last record.
                let records = buffer.cast::<u64>().read_unaligned() as usize / RECORD_BYTE_COUNT;
                settle(buffer, records);
                give(count, records as u32)
            }
            Err(why) => why,
        }
    }
}

/// What the game writes into a container at once.
struct Update {
    container: String,
    display_name: String,
    blobs: BTreeMap<String, Vec<u8>>,
}

/// `XGameSaveCreateUpdate`.
unsafe extern "system" fn begin_update(
    _: *const Object,
    container: *const OpenContainer,
    display_name: *const c_char,
    out: *mut *mut Update,
) -> Code {
    // SAFETY: the game's container, text and variable.
    unsafe {
        let Some(OpenContainer(container)) = container.as_ref() else { return WRONG_ARGUMENT };
        match name(display_name) {
            Ok(display_name) => {
                let update = Update { container: container.clone(), display_name, blobs: BTreeMap::new() };
                give(out, Box::into_raw(Box::new(update)))
            }
            Err(why) => why,
        }
    }
}

unsafe extern "system" fn close_update(_: *const Object, update: *mut Update) {
    if !update.is_null() {
        // SAFETY: `begin_update` gave it, and it is closed once.
        drop(unsafe { Box::from_raw(update) });
    }
}

/// `XGameSaveSubmitBlobWrite`.
unsafe extern "system" fn write(_: *const Object, update: *mut Update, blob: *const c_char, bytes: *const u8, count: usize) -> Code {
    // SAFETY: the game's update, text and bytes.
    unsafe {
        let Some(update) = update.as_mut().filter(|_| !bytes.is_null()) else { return WRONG_ARGUMENT };
        code(name(blob).map(|name| update.blobs.insert(name, std::slice::from_raw_parts(bytes, count).to_vec())))
    }
}

/// `XGameSaveSubmitUpdateAsync`. The game may close the update before the call is done.
unsafe extern "system" fn submit(_: *const Object, update: *mut Update, block: *mut Block) -> Code {
    // SAFETY: the game's update.
    let Some(update) = (unsafe { update.as_mut() }) else { return WRONG_ARGUMENT };
    let (name, display_name) = (update.container.clone(), update.display_name.clone());
    let blobs = Mutex::new(std::mem::take(&mut update.blobs));
    let work = move || {
        let mut blobs = std::mem::take(&mut *blobs.lock().unwrap_or_else(PoisonError::into_inner));
        let change = |container: &mut Container| {
            container.display_name.clone_from(&display_name);
            container.blobs.append(&mut blobs);
        };
        saves()?.update(&name, change).map_err(code_of).map(|()| Vec::new())
    };
    // SAFETY: the game's block.
    unsafe { later(block, submit as *const c_void, work) }
}

unsafe extern "system" fn submitted(_: *const Object, block: *mut Block) -> Code {
    // SAFETY: the game's block.
    unsafe { calls::status(block, false) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blobs_lie_together_in_the_room_the_game_counts_and_point_into_it() {
        let blobs = [("Header".to_owned(), vec![1, 2, 3]), ("Data".to_owned(), vec![4; 9])];
        let mut bytes = together(&blobs);
        let game_counts = |(name, bytes): &(String, Vec<u8>)| bytes.len() + name.len() + 0x19;
        assert_eq!(bytes.len(), blobs.iter().map(game_counts).sum::<usize>());
        // SAFETY: two records, just made.
        unsafe { settle(bytes.as_mut_ptr(), 2) };
        let word = |at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
        let place = |at: usize| (word(at) - bytes.as_ptr().addr() as u64) as usize;
        assert_eq!(&bytes[place(24)..][..5], b"Data\0");
        assert_eq!((word(32), &bytes[place(40)..]), (9, &[4_u8; 9][..]));
    }
}
