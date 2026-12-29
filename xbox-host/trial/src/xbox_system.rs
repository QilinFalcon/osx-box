//! The runtime as the game opens it: by name, from x86-64 code, with calls back into it.
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryA};

type Object = *const *const usize;
type Method = unsafe extern "system" fn(Object, usize, usize, usize, usize, usize) -> i32;

const TASKS: u128 = 0x283462EBC9E3BE9440301FCF073B7DCB;
const SAVES: u128 = 0xF9936590DA9A358E40A3F14A1BFFF3AF;
const LOCAL_FOLDER: u128 = 0xD6072AE6BD37378C41D95A7E41A4E10C;
const USERS: u128 = 0xE032CE55BBCC8EA3476391F901ACD177;
/// `XTaskQueueDispatchMode`: when asked; on the pool.
const WHEN_ASKED: usize = 0;
const ON_THE_POOL: usize = 1;
const COMPLETION: usize = 1;
const FIVE_SECONDS: usize = 5000;

/// `XAsyncBlock`.
#[repr(C)]
struct Block {
    queue: usize,
    context: *const AtomicU32,
    when_done: usize,
    of_the_runtime: [usize; 4],
}

unsafe extern "system" fn work(block: *mut Block) -> i32 {
    // SAFETY: the counter of the check that runs.
    unsafe { (*(*block).context).fetch_add(1, Ordering::AcqRel) };
    0
}

unsafe extern "system" fn when_done(block: *mut Block) {
    // SAFETY: as above.
    unsafe { (*(*block).context).fetch_add(10, Ordering::AcqRel) };
}

/// # Safety
/// The words are what the method at this offset takes.
unsafe fn call(object: Object, offset: usize, words: [usize; 5]) -> i32 {
    let [a, b, c, d, e] = words;
    // SAFETY: as the caller says; more words than a method takes do no harm.
    unsafe {
        let method: Method = std::mem::transmute((*object).byte_add(offset).read());
        method(object, a, b, c, d, e)
    }
}

fn interface(name: u128) -> Option<Object> {
    type Query = unsafe extern "system" fn(*const u128, *const u128, *mut Object) -> i32;
    let mut object = std::ptr::null();
    // SAFETY: the runtime's own function, called as the game calls it.
    unsafe {
        let query = GetProcAddress(LoadLibraryA(c"xgameruntime.dll".as_ptr().cast()), c"QueryApiImpl".as_ptr().cast())?;
        let query: Query = std::mem::transmute(query);
        (query(&name, &name, &mut object) == 0).then_some(object)
    }
}

/// Work on the pool, then the completion on this thread, then the end of the queue.
fn a_call_goes_through(tasks: Object) -> bool {
    let counter = AtomicU32::new(0);
    let mut queue = 0_usize;
    // SAFETY: block, counter and queue live until the call is over.
    unsafe {
        call(tasks, 0x60, [ON_THE_POOL, WHEN_ASKED, (&raw mut queue).addr(), 0, 0]);
        let when_done = when_done as *const c_void as usize;
        let mut block = Block { queue, context: &counter, when_done, of_the_runtime: [0; 4] };
        let block = (&raw mut block).addr();
        let is_begun = call(tasks, 0x30, [block, work as *const c_void as usize, 0, 0, 0]) == 0;
        let is_told = call(tasks, 0x80, [queue, COMPLETION, FIVE_SECONDS, 0, 0]) as u8 == 1;
        let is_done = call(tasks, 0x18, [block, 1, 0, 0, 0]) == 0 && counter.load(Ordering::Acquire) == 11;
        let is_ended = call(tasks, 0xB0, [queue, 0, 0, 0, 0]) == 0;
        call(tasks, 0x88, [queue, 0, 0, 0, 0]);
        is_begun && is_told && is_done && is_ended
    }
}

fn a_user_is_added(tasks: Object, users: Object) -> bool {
    let mut block = Block { queue: 0, context: std::ptr::null(), when_done: 0, of_the_runtime: [0; 4] };
    let block = (&raw mut block).addr();
    let (mut user, mut id) = (0_usize, 0_usize);
    // SAFETY: the variables live until each call is over.
    unsafe {
        call(users, 0x38, [0, block, 0, 0, 0]) == 0
            && call(tasks, 0x18, [block, 1, 0, 0, 0]) == 0
            && call(users, 0x40, [block, (&raw mut user).addr(), 0, 0, 0]) == 0
            && call(users, 0x58, [user, (&raw mut id).addr(), 0, 0, 0]) == 0
            && id != 0
    }
}

/// Of an asynchronous call, begun by `begin` with the block it gets.
fn ends_well(tasks: Object, begin: impl FnOnce(usize) -> i32) -> Option<Box<Block>> {
    let mut block = Box::new(Block { queue: 0, context: std::ptr::null(), when_done: 0, of_the_runtime: [0; 4] });
    let at = (&raw mut *block).addr();
    // SAFETY: the block lives until the call is over.
    (begin(at) == 0 && unsafe { call(tasks, 0x18, [at, 1, 0, 0, 0]) } == 0).then_some(block)
}

unsafe extern "system" fn hear_a_container(info: *const [u64; 6], heard: *mut [u64; 6]) -> bool {
    // SAFETY: the check's variable; the texts are looked at only here.
    unsafe {
        let mut info = info.read();
        info[0] = u64::from(std::ffi::CStr::from_ptr(info[0] as *const _) == c"SARC0007");
        info[1] = u64::from(std::ffi::CStr::from_ptr(info[1] as *const _) == c"a trial");
        if info[0] == 1 {
            heard.write(info);
        }
        info[0] == 0
    }
}

/// Written as the game writes a save, seen in the list, read, and deleted.
fn a_save_is_kept(tasks: Object, saves: Object) -> Option<bool> {
    const NAME: &std::ffi::CStr = c"SARC0007";
    const BLOB: &std::ffi::CStr = c"Save Game Data";
    let data = [7_u8; 1000];
    let (mut provider, mut container, mut update) = (0_usize, 0_usize, 0_usize);
    // SAFETY: the variables live until each call is over.
    unsafe {
        let opened = ends_well(tasks, |block| call(saves, 0x20, [1, c"".as_ptr().addr(), 0, block, 0]))?;
        let is_open = call(saves, 0x28, [(&raw const *opened).addr(), (&raw mut provider).addr(), 0, 0, 0]) == 0
            && call(saves, 0x80, [provider, NAME.as_ptr().addr(), (&raw mut container).addr(), 0, 0]) == 0
            && call(saves, 0xB8, [container, c"a trial".as_ptr().addr(), (&raw mut update).addr(), 0, 0]) == 0
            && call(saves, 0xC8, [update, BLOB.as_ptr().addr(), data.as_ptr().addr(), data.len(), 0]) == 0;
        let written = ends_well(tasks, |block| call(saves, 0xE0, [update, block, 0, 0, 0]))?;
        let is_written = call(saves, 0xE8, [(&raw const *written).addr(), 0, 0, 0, 0]) == 0;
        call(saves, 0xC0, [update, 0, 0, 0, 0]);
        let mut heard = [0_u64; 6];
        call(saves, 0x70, [provider, (&raw mut heard).addr(), hear_a_container as *const c_void as usize, 0, 0]);
        let is_listed = heard[..2] == [1, 1] && heard[2] as u32 == 1 && heard[3] == 1000;
        let names = [BLOB.as_ptr()];
        let read = ends_well(tasks, |block| call(saves, 0xA8, [container, names.as_ptr().addr(), 1, block, 0]))?;
        let (mut buffer, mut count) = (vec![0_u8; 1000 + 0x19 + 14], 0_u32);
        let words = [(&raw const *read).addr(), buffer.len(), buffer.as_mut_ptr().addr(), (&raw mut count).addr(), 0];
        let is_read = call(saves, 0xB0, words) == 0 && count == 1 && {
            let [name, byte_count, bytes] = buffer.as_ptr().cast::<[usize; 3]>().read_unaligned();
            std::ffi::CStr::from_ptr(name as *const _) == BLOB && std::slice::from_raw_parts(bytes as *const u8, byte_count) == data
        };
        ends_well(tasks, |block| call(saves, 0x58, [provider, NAME.as_ptr().addr(), block, 0, 0]))?;
        let is_gone = call(saves, 0xA8, [container, names.as_ptr().addr(), 1, 0, 0]) != 0;
        call(saves, 0x88, [container, 0, 0, 0, 0]);
        Some(is_open && is_written && is_listed && is_read && is_gone)
    }
}

/// The game puts its folder's name right behind the path, and `/` behind that.
fn a_setting_is_kept(folder: Object) -> std::io::Result<bool> {
    const PATH: usize = 0x20;
    let (mut room, mut used) = ([0_u8; 256], 0_usize);
    // SAFETY: as the game asks, with variables that outlive the call.
    let code = unsafe { call(folder, PATH, [room.len(), room.as_mut_ptr().addr(), (&raw mut used).addr(), 0, 0]) };
    let path = std::ffi::CStr::from_bytes_until_nul(&room).map_err(std::io::Error::other)?;
    let folder = format!("{}settings/", path.to_str().map_err(std::io::Error::other)?);
    std::fs::create_dir_all(&folder)?;
    std::fs::write(format!("{folder}trial"), "kept")?;
    let kept = std::fs::read(r"P:\settings\trial")?;
    std::fs::remove_file(format!("{folder}trial"))?;
    Ok(code == 0 && kept == b"kept")
}

/// A call that stays away longer than a call should: the host writes down where its thread
/// stands. Nothing arrives at the queue, so the runtime waits as long as it is told.
///
/// # Safety
/// As of `call`.
#[inline(never)]
unsafe fn hang_in_a_call(tasks: Object) -> bool {
    const LONGER_THAN_A_CALL_MAY_TAKE: usize = 6500;
    let mut queue = 0_usize;
    // SAFETY: as above.
    unsafe {
        call(tasks, 0x60, [WHEN_ASKED, WHEN_ASKED, (&raw mut queue).addr(), 0, 0]) == 0
            && call(tasks, 0x80, [queue, COMPLETION, LONGER_THAN_A_CALL_MAY_TAKE, 0, 0]) as u8 == 0
    }
}

fn a_call_that_hangs_is_written_down(tasks: Object) -> bool {
    // SAFETY: the runtime's own object.
    if !unsafe { hang_in_a_call(tasks) } {
        return false;
    }
    let stops = std::env::var_os("HOST_OWN_FOLDER").map(|folder| std::path::Path::new(&folder).join("stops"));
    let records = stops.and_then(|stops| std::fs::read_dir(stops).ok()).into_iter().flatten().flatten();
    let record = records.filter(|record| record.file_name().to_string_lossy().starts_with("not back from")).map(|record| record.path());
    // The function that hung is among the callers.
    let begin = hang_in_a_call as *const c_void as usize;
    record.filter_map(|record| std::fs::read_to_string(record).ok()).any(|text| {
        let callers = text.split_once("\ncallers\n").map_or("", |(_, callers)| callers);
        let places = callers.split_whitespace().filter_map(|word| usize::from_str_radix(word, 16).ok());
        places.into_iter().any(|place| (begin..begin + 0x400).contains(&place))
    })
}

pub fn checks() -> [(&'static str, bool); 5] {
    let (tasks, users, saves) = (interface(TASKS), interface(USERS), interface(SAVES));
    [
        (
            "a setting is kept in the game's local folder",
            interface(LOCAL_FOLDER).is_some_and(|folder| a_setting_is_kept(folder).unwrap_or(false)),
        ),
        (
            "a save is written, listed, read and deleted",
            tasks.zip(saves).and_then(|(tasks, saves)| a_save_is_kept(tasks, saves)) == Some(true),
        ),
        ("work on a task queue is done, told and over", tasks.is_some_and(a_call_goes_through)),
        ("a user is added without a queue of the game", tasks.zip(users).is_some_and(|(tasks, users)| a_user_is_added(tasks, users))),
        ("a call that hangs is written down, with its callers", tasks.is_some_and(a_call_that_hangs_is_written_down)),
    ]
}
