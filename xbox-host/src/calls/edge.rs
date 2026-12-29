//! The memory of the stubs, and the functions behind them.
use super::open::{Open, OpenCalls};
use super::stubs::{MOST_FUNCTIONS, STUB_BYTE_COUNT, UNWIND, shared, stub};
use super::{CALL_COUNT, Calls};
use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
use windows_sys::Win32::System::Diagnostics::Debug::{IMAGE_RUNTIME_FUNCTION_ENTRY, IMAGE_RUNTIME_FUNCTION_ENTRY_0, RtlAddFunctionTable};
use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, PAGE_READWRITE, VirtualAlloc};

/// The shared part, and what tells Windows of its frame, lie in front of the stubs.
const SHARED_BYTE_COUNT: usize = 2048;
const UNWIND_AT: usize = SHARED_BYTE_COUNT - 64;
const FUNCTION_TABLE_AT: usize = SHARED_BYTE_COUNT - 32;

struct Watch {
    calls: &'static Calls,
    code: usize,
    targets: usize,
    names: Mutex<Vec<String>>,
}

static WATCH: OnceLock<Option<Watch>> = OnceLock::new();

/// Memory that stays as long as the process.
fn memory(byte_count: usize, protection: u32) -> Option<*mut u8> {
    // SAFETY: new memory where Windows likes.
    let memory = unsafe { VirtualAlloc(std::ptr::null(), byte_count, MEM_RESERVE | MEM_COMMIT, protection) };
    (!memory.is_null()).then_some(memory.cast())
}

fn begin() -> Option<Watch> {
    let calls = memory(size_of::<Calls>(), PAGE_READWRITE)?;
    let targets = memory(2 * MOST_FUNCTIONS * size_of::<usize>(), PAGE_READWRITE)?;
    let code = memory(SHARED_BYTE_COUNT + MOST_FUNCTIONS * STUB_BYTE_COUNT, PAGE_EXECUTE_READWRITE)?;
    let shared = shared(calls.addr() as u64, CALL_COUNT, targets.addr() as u64);
    assert!(shared.len() <= UNWIND_AT, "the shared part has room");
    // SAFETY: all lies in the new memory, apart from each other; zeros are no calls yet.
    unsafe {
        code.copy_from_nonoverlapping(shared.as_ptr(), shared.len());
        code.add(UNWIND_AT).copy_from_nonoverlapping(UNWIND.as_ptr(), UNWIND.len());
        let table = code.add(FUNCTION_TABLE_AT).cast::<IMAGE_RUNTIME_FUNCTION_ENTRY>();
        table.write(IMAGE_RUNTIME_FUNCTION_ENTRY {
            BeginAddress: 0,
            EndAddress: shared.len() as u32,
            Anonymous: IMAGE_RUNTIME_FUNCTION_ENTRY_0 { UnwindInfoAddress: UNWIND_AT as u32 },
        });
        RtlAddFunctionTable(table, 1, code.addr() as u64);
        Some(Watch { calls: &*calls.cast(), code: code.addr(), targets: targets.addr(), names: Mutex::default() })
    }
}

fn watch() -> Option<&'static Watch> {
    WATCH.get_or_init(begin).as_ref()
}

/// What the game is to call in place of `function`; the function itself where there is no
/// more room.
pub fn watched(name: String, function: *const c_void) -> *const c_void {
    let Some(watch) = watch() else { return function };
    let mut names = watch.names.lock().unwrap_or_else(PoisonError::into_inner);
    let number = names.len();
    if number == MOST_FUNCTIONS {
        return function;
    }
    let at = SHARED_BYTE_COUNT + number * STUB_BYTE_COUNT;
    let stub = stub(number as u32, -(at as i32));
    // SAFETY: the place of this number, which nobody calls before it is handed out.
    unsafe {
        std::ptr::with_exposed_provenance_mut::<*const c_void>(watch.targets).add(number).write(function);
        std::ptr::with_exposed_provenance_mut::<u8>(watch.code + at).copy_from_nonoverlapping(stub.as_ptr(), stub.len());
    }
    names.push(name);
    std::ptr::with_exposed_provenance(watch.code + at)
}

/// A copy of a table of `COUNT` methods, for good, with those from `first` on watched.
///
/// # Safety
/// `methods` has as many entries.
pub unsafe fn watched_table<const COUNT: usize>(
    name: &str,
    methods: *const *const c_void,
    first: usize,
) -> &'static [*const c_void; COUNT] {
    // SAFETY: as the caller says.
    let methods = unsafe { methods.cast::<[*const c_void; COUNT]>().read() };
    let mut index = 0;
    Box::leak(Box::new(methods.map(|method| {
        let at = index;
        index += 1;
        if at < first { method } else { watched(format!("{name}+{:#x}", at * size_of::<usize>()), method) }
    })))
}

/// How often each function was called that was called at all.
pub fn counted() -> String {
    let Some(watch) = watch() else { return String::new() };
    let Ok(names) = watch.names.try_lock() else { return String::new() };
    let counts = std::ptr::with_exposed_provenance::<AtomicU64>(watch.targets).wrapping_add(MOST_FUNCTIONS);
    // SAFETY: each named function has its count there.
    let count = |number: usize| unsafe { &*counts.add(number) }.load(Ordering::Relaxed);
    let called = names.iter().enumerate().map(|(number, name)| (count(number), name)).filter(|(count, _)| *count != 0);
    called.map(|(count, name)| format!("{count:>9}  {name}\n")).collect()
}

/// The last calls, for a report; nothing where another thread holds the names.
pub fn told(count: usize, thread: Option<u32>) -> String {
    let Some(watch) = watch() else { return String::new() };
    watch.names.try_lock().map_or_else(|_| String::new(), |names| watch.calls.told(&names, count, thread))
}

/// The calls `open` finds too long under way, each with the name of its function.
pub fn too_long(open: &mut OpenCalls) -> Vec<(Open, String)> {
    let Some(watch) = watch() else { return Vec::new() };
    let late = open.look(watch.calls, std::time::Instant::now());
    let names = watch.names.lock().unwrap_or_else(PoisonError::into_inner);
    late.into_iter().filter_map(|call| Some((call, names.get(call.function as usize)?.clone()))).collect()
}
