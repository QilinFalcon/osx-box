//! The objects of the console's DirectStorage, as the game uses them: one factory, files,
//! queues and lists of statuses.
use super::game_file::GameFile;
use super::order::{Order, Turn};
use super::reader::{Brought, Piece, Source};
use super::request::{NotRead, Options, Record};
use crate::memory::Bytes;
use crate::memory::edge::places_in_pages;
use crate::refusals::{NOT_THERE, give_up, refuse};
use std::ffi::{c_char, c_void};
use std::sync::atomic::{AtomicI32, AtomicU64, Ordering};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;
use windows_core::{AsImpl, GUID, HRESULT, IUnknown, IUnknown_Vtbl, Interface, PCWSTR, implement, interface};

const DONE: HRESULT = HRESULT(0);
const PENDING: HRESULT = HRESULT(0x8000_000A_u32 as i32);
const FAILED: HRESULT = HRESULT(0x8000_4005_u32 as i32);
const NOT_SUPPORTED: HRESULT = HRESULT(0x8007_0032_u32 as i32);

/// The names in `game_scarlett_master`; methods the game does not call are named by their offset.
#[interface("62959d11-d45f-4884-a0a3-f7862ea243ae")]
unsafe trait Factory: IUnknown {
    fn at_18(&self) -> HRESULT;
    fn open_file(&self, path: PCWSTR, name: *const GUID, out: *mut *mut c_void) -> HRESULT;
    fn make_statuses(&self, count: u32, label: *const c_char, name: *const GUID, out: *mut *mut c_void) -> HRESULT;
    fn at_30(&self) -> HRESULT;
    fn at_38(&self) -> HRESULT;
    fn set_staging_byte_count(&self, byte_count: u32) -> HRESULT;
    fn at_48(&self) -> HRESULT;
    fn make_queue(&self, description: *const c_void, name: *const GUID, out: *mut *mut c_void) -> HRESULT;
}

#[interface("43704f9f-27c6-4a9f-8815-d16527894df4")]
unsafe trait OpenFile: IUnknown {
    fn close(&self);
    fn information(&self) -> HRESULT;
}

#[interface("3c02cb0c-c050-4195-99a1-a1ce94ba33c5")]
unsafe trait Requests: IUnknown {
    fn read(&self, record: *const Record);
    fn tell(&self, statuses: *mut c_void, index: u32);
    fn at_28(&self);
    fn submit(&self);
    fn at_38(&self);
    fn close(&self);
}

#[interface("cd66d752-2786-44f7-9070-e2a6fdad3f1b")]
unsafe trait Statuses: IUnknown {
    fn is_complete(&self, index: u32) -> bool;
    fn code(&self, index: u32) -> HRESULT;
}

/// Reads the game put into a queue, by whether it has submitted them; and those submitted whose
/// bytes are not there yet.
static PUT: AtomicU64 = AtomicU64::new(0);
static SUBMITTED: AtomicU64 = AtomicU64::new(0);
static UNDER_WAY: Mutex<BTreeMap<u64, (String, Instant)>> = Mutex::new(BTreeMap::new());

pub fn under_way() -> String {
    let (submitted, put) = (SUBMITTED.load(Ordering::Relaxed), PUT.load(Ordering::Relaxed));
    let reads = lock(&UNDER_WAY);
    let mut text = format!("reads: put {put}, submitted {submitted}, under way {}\n", reads.len());
    for (what, since) in reads.values().take(20) {
        text += &format!("  for {} ms: {what}\n", since.elapsed().as_millis());
    }
    text
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// # Safety
/// `out` is the game's variable.
unsafe fn give(out: *mut *mut c_void, object: impl Interface) -> HRESULT {
    // SAFETY: as the caller says.
    unsafe { out.write(object.into_raw()) };
    DONE
}

fn not_seen(method: &'static str) -> HRESULT {
    refuse(method, "the game was not seen to call it");
    NOT_SUPPORTED
}

#[implement(Factory)]
struct TheFactory;

impl Factory_Impl for TheFactory_Impl {
    unsafe fn at_18(&self) -> HRESULT {
        not_seen("the reads' factory +0x18")
    }

    unsafe fn open_file(&self, path: PCWSTR, _: *const GUID, out: *mut *mut c_void) -> HRESULT {
        // SAFETY: the game's text, which ends with a zero.
        let path = unsafe { path.to_hstring() }.to_os_string();
        match GameFile::open(path.as_ref(), crate::settings::light_packs().as_deref()) {
            // SAFETY: the game's variable.
            Ok(file) => unsafe { give(out, OpenFile::from(AFile(Arc::new(file)))) },
            Err(error) => {
                NOT_THERE.count("DirectStorage", format_args!("{}: {error}", path.display()));
                error.raw_os_error().map_or(FAILED, |code| HRESULT::from_win32(code as u32))
            }
        }
    }

    unsafe fn make_statuses(&self, count: u32, _: *const c_char, _: *const GUID, out: *mut *mut c_void) -> HRESULT {
        let codes = (0..count).map(|_| AtomicI32::new(DONE.0)).collect();
        // SAFETY: the game's variable.
        unsafe { give(out, Statuses::from(SomeStatuses { codes })) }
    }

    unsafe fn at_30(&self) -> HRESULT {
        not_seen("the reads' factory +0x30")
    }

    unsafe fn at_38(&self) -> HRESULT {
        not_seen("the reads' factory +0x38")
    }

    /// Each reader has room of its own, as large as its piece needs.
    unsafe fn set_staging_byte_count(&self, _byte_count: u32) -> HRESULT {
        DONE
    }

    unsafe fn at_48(&self) -> HRESULT {
        not_seen("the reads' factory +0x48")
    }

    /// The description says how many requests fit, from where, and how urgent they are. Ours
    /// has no end, takes both sources, and all of the game's are equally urgent.
    unsafe fn make_queue(&self, _description: *const c_void, _: *const GUID, out: *mut *mut c_void) -> HRESULT {
        // SAFETY: the game's variable.
        unsafe { give(out, Requests::from(AQueue::default())) }
    }
}

#[implement(OpenFile)]
struct AFile(Arc<GameFile>);

impl OpenFile_Impl for AFile_Impl {
    /// The file closes with its last request.
    unsafe fn close(&self) {}

    unsafe fn information(&self) -> HRESULT {
        not_seen("a file of the reads +0x20")
    }
}

#[implement(Statuses)]
struct SomeStatuses {
    codes: Box<[AtomicI32]>,
}

impl Statuses_Impl for SomeStatuses_Impl {
    unsafe fn is_complete(&self, index: u32) -> bool {
        // SAFETY: as of the method below.
        unsafe { self.code(index) != PENDING }
    }

    unsafe fn code(&self, index: u32) -> HRESULT {
        self.codes.get(index as usize).map_or(FAILED, |code| HRESULT(code.load(Ordering::Acquire)))
    }
}

/// One status to be told.
struct ToTell {
    statuses: Statuses,
    index: u32,
}

// SAFETY: the object's count is atomic, and so are its codes.
unsafe impl Send for ToTell {}

impl ToTell {
    fn write(self, code: HRESULT) {
        // SAFETY: the game gave an object of `make_statuses`, the only one that has this name.
        let statuses: &SomeStatuses = unsafe { self.statuses.as_impl() };
        if let Some(status) = statuses.codes.get(self.index as usize) {
            status.store(code.0, Ordering::Release);
        }
    }
}

fn tell(told: Vec<ToTell>) {
    told.into_iter().for_each(|status| status.write(DONE));
}

#[implement(Requests)]
#[derive(Default)]
struct AQueue {
    order: Arc<Mutex<Order<ToTell>>>,
    not_submitted: Mutex<Vec<(Turn, Record)>>,
}

/// # Safety
/// The record is the game's, and what it names is there.
unsafe fn piece(record: &Record) -> Result<Piece, NotRead> {
    let (options, packing) = (record.options()?, record.packing()?);
    let packed_byte_count = record.packed_byte_count as usize;
    let source = if options.contains(Options::FROM_MEMORY) {
        Source::Memory(Bytes { at: record.source, count: record.packed_byte_count.into() })
    } else {
        let object = std::ptr::with_exposed_provenance_mut(record.source as usize);
        // SAFETY: the game names a file by the object `open_file` gave, the only one with this name.
        let file = unsafe {
            let file: &AFile = OpenFile::from_raw_borrowed(&object).ok_or(NotRead::NoFile)?.as_impl();
            Arc::clone(&file.0)
        };
        Source::File { file, offset: record.source_offset }
    };
    let targets = if options.contains(Options::TO_PHYSICAL_PAGES) {
        let words = std::ptr::with_exposed_provenance(record.target as usize);
        // SAFETY: as the caller says: there is a word for each page the bytes reach.
        unsafe { places_in_pages(words, record.offset_in_page.into(), record.byte_count.into()) }?
    } else {
        vec![Bytes { at: record.target, count: record.byte_count.into() }]
    };
    Ok(Piece { source, packed_byte_count, packing, targets })
}

impl Requests_Impl for AQueue_Impl {
    /// Nothing is looked at yet: the game shows the pages a read goes to after it has put the
    /// read into the queue, right before it submits (1400e88f0), and only then are the words
    /// of the pages right.
    unsafe fn read(&self, record: *const Record) {
        let turn = lock(&self.order).request();
        // SAFETY: the game's record.
        lock(&self.not_submitted).push((turn, unsafe { *record }));
        PUT.fetch_add(1, Ordering::Relaxed);
    }

    unsafe fn tell(&self, statuses: *mut c_void, index: u32) {
        // SAFETY: the game names an object `make_statuses` gave.
        let Some(statuses) = (unsafe { Statuses::from_raw_borrowed(&statuses) }) else { return };
        ToTell { statuses: statuses.clone(), index }.write(PENDING);
        tell(lock(&self.order).status(ToTell { statuses: statuses.clone(), index }));
    }

    unsafe fn at_28(&self) {
        _ = not_seen("a queue of reads +0x28");
    }

    /// The game waits for a read and never asks how it went, so one that fails ends the run.
    unsafe fn submit(&self) {
        for (turn, record) in std::mem::take(&mut *lock(&self.not_submitted)) {
            // SAFETY: the game's record, with all that it names in its place now.
            let piece = unsafe { piece(&record) }.unwrap_or_else(|why| give_up("a read", format_args!("{record}: {why}")));
            let (order, source) = (Arc::clone(&self.order), piece.source.to_string());
            let number = SUBMITTED.fetch_add(1, Ordering::Relaxed);
            lock(&UNDER_WAY).insert(number, (source.clone(), Instant::now()));
            piece.bring_later(crate::memory::edge::about_to_bring, move |brought| match brought {
                Ok(Brought { targets, lies }) => {
                    targets.into_iter().for_each(|target| crate::memory::edge::brought(target, lies));
                    lock(&UNDER_WAY).remove(&number);
                    tell(lock(&order).ended(turn));
                }
                Err(why) => give_up("a read", format_args!("{source}, {record}: {why}")),
            });
        }
    }

    unsafe fn at_38(&self) {
        _ = not_seen("a queue of reads +0x38");
    }

    /// Reads under way go on to their end.
    unsafe fn close(&self) {}
}

/// # Safety
/// `out` is the game's variable.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DStorageGetFactory(_name: *const GUID, out: *mut *mut c_void) -> HRESULT {
    // SAFETY: as the caller says.
    unsafe { give(out, Factory::from(TheFactory)) }
}
