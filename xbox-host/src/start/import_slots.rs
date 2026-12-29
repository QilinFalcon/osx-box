//! The game's imports: what each is called and the slot its calls go through, which the host
//! writes where it stands in for a function of Wine's or watches one.
use super::{headers, image_of_the_game, write};
use std::ffi::{CStr, c_char, c_void};
use windows_sys::Win32::System::Diagnostics::Debug::IMAGE_DIRECTORY_ENTRY_IMPORT;
use windows_sys::Win32::System::SystemServices::{IMAGE_IMPORT_BY_NAME, IMAGE_IMPORT_DESCRIPTOR, IMAGE_ORDINAL_FLAG64};

pub struct Import {
    pub module: String,
    /// Its number where it has no name.
    pub name: String,
    slot: *mut u64,
}

impl Import {
    pub fn function(&self) -> *const c_void {
        // SAFETY: a slot of the loaded image.
        unsafe { self.slot.read() as *const c_void }
    }

    /// False where the slot cannot be written.
    ///
    /// # Safety
    /// `function` has the signature of the one it replaces, and no thread of the game runs yet.
    pub unsafe fn lead_to(&self, function: *const c_void) -> bool {
        // SAFETY: as the caller says.
        unsafe { write(self.slot.cast(), &(function as u64).to_le_bytes()) }
    }
}

/// All of them, once Wine has bound them.
pub fn all() -> Vec<Import> {
    let image = image_of_the_game();
    let mut found = Vec::new();
    // SAFETY: Wine has read the same tables to bind the image; each ends with an empty entry.
    unsafe {
        let text = |offset: usize| CStr::from_ptr(image.add(offset).cast::<c_char>()).to_string_lossy().into_owned();
        let directory = (*headers(image)).OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_IMPORT as usize].VirtualAddress;
        let mut module = image.add(directory as usize).cast::<IMAGE_IMPORT_DESCRIPTOR>();
        while (*module).Name != 0 {
            let names = image.add((*module).Anonymous.OriginalFirstThunk as usize).cast::<u64>();
            let slots = image.add((*module).FirstThunk as usize).cast::<u64>();
            for index in (0..).take_while(|index| *names.add(*index) != 0) {
                let entry = *names.add(index);
                let name = if entry & IMAGE_ORDINAL_FLAG64 == 0 {
                    text(entry as usize + std::mem::offset_of!(IMAGE_IMPORT_BY_NAME, Name))
                } else {
                    format!("#{}", entry as u16)
                };
                found.push(Import { module: text((*module).Name as usize), name, slot: slots.add(index) });
            }
            module = module.add(1);
        }
    }
    found
}

/// False where the game does not import the name exactly once, or the slot cannot be written.
///
/// # Safety
/// As `Import::lead_to`.
pub unsafe fn replace(name: &str, function: *const c_void) -> bool {
    let mut named = all().into_iter().filter(|import| import.name == name);
    // SAFETY: as the caller says.
    matches!((named.next(), named.next()), (Some(import), None) if unsafe { import.lead_to(function) })
}
