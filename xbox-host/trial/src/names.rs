//! Whether every import of a program finds its function here. The program's file is only read.
use object::LittleEndian as LE;
use object::read::pe::{ImageThunkData, PeFile64};
use std::error::Error;
use std::ffi::CString;
use windows_sys::Win32::System::LibraryLoader::{DONT_RESOLVE_DLL_REFERENCES, GetProcAddress, LoadLibraryExA};

/// The imports without a function, as `module!name`, and how many there are in all.
pub fn not_found(program: &std::path::Path) -> Result<(Vec<String>, usize), Box<dyn Error>> {
    let bytes = std::fs::read(program)?;
    // The libraries that come with a program are found from its folder.
    std::env::set_current_dir(program.parent().ok_or("a program without a folder")?)?;
    let file = PeFile64::parse(&*bytes)?;
    let table = file.import_table()?.ok_or("a program without imports")?;
    let (mut not_found, mut count) = (Vec::new(), 0);
    let mut modules = table.descriptors()?;
    while let Some(module) = modules.next()? {
        let module_name = std::str::from_utf8(table.name(module.name.get(LE))?)?;
        // SAFETY: an ended name. The library is only mapped: none of its code runs.
        let library =
            unsafe { LoadLibraryExA(CString::new(module_name)?.as_ptr().cast(), std::ptr::null_mut(), DONT_RESOLVE_DLL_REFERENCES) };
        let mut thunks = table.thunks(module.original_first_thunk.get(LE))?;
        while let Some(thunk) = thunks.next::<object::pe::ImageNtHeaders64>()? {
            count += 1;
            let (name, asked) = if thunk.is_ordinal() {
                (format!("#{}", thunk.ordinal()), None)
            } else {
                let name = table.hint_name(thunk.address())?.1;
                (String::from_utf8_lossy(name).into_owned(), Some(CString::new(name)?))
            };
            let word = asked.as_ref().map_or(thunk.ordinal() as usize as *const u8, |name| name.as_ptr().cast());
            // SAFETY: a name that ends, or a number, which stands in the pointer's place.
            if library.is_null() || unsafe { GetProcAddress(library, word) }.is_none() {
                not_found.push(format!("{module_name}!{name}"));
            }
        }
    }
    Ok((not_found, count))
}
