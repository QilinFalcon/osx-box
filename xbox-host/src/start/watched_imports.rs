//! Which of the game's calls the host writes down (`calls`): those that ask the console for
//! something. Not those that only compute or wait, which come by the million and would push
//! the others out.
use super::import_slots::{self, Import};
use crate::calls::edge::watched;
use windows_sys::Win32::System::Memory::{
    MEMORY_BASIC_INFORMATION, PAGE_EXECUTE, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY, VirtualQuery,
};

const NOT_WATCHED: [&str; 16] = [
    "api-ms-win-core-debug",
    "api-ms-win-core-errorhandling",
    "api-ms-win-core-interlocked",
    "api-ms-win-core-localization",
    "api-ms-win-core-processthreads",
    "api-ms-win-core-profile",
    "api-ms-win-core-rtlsupport",
    "api-ms-win-core-string",
    "api-ms-win-core-synch",
    "api-ms-win-core-sysinfo",
    "api-ms-win-crt",
    "api-ms-win-core-datetime",
    "MSVCP140",
    "VCRUNTIME140",
    "KERNEL32",
    "ntdll",
];

/// An import may be a variable, which must stay where it is.
fn is_code(import: &Import) -> bool {
    let mut memory = MEMORY_BASIC_INFORMATION::default();
    // SAFETY: asks about an address, whatever lies there.
    unsafe { VirtualQuery(import.function(), &mut memory, size_of::<MEMORY_BASIC_INFORMATION>()) };
    matches!(memory.Protect & 0xff, PAGE_EXECUTE | PAGE_EXECUTE_READ | PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY)
}

/// After all stand-ins have their places, before the game runs.
pub fn watch() {
    let is_watched = |import: &Import| !NOT_WATCHED.iter().any(|module| import.module.starts_with(module)) && is_code(import);
    for import in import_slots::all().into_iter().filter(is_watched) {
        let name = format!("{}!{}", import.module, import.name);
        // SAFETY: what is watched keeps its signature, and no thread of the game runs yet.
        unsafe { import.lead_to(watched(name, import.function())) };
    }
}
