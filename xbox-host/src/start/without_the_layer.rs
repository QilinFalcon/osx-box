//! For the trial program, which has no graphics: sections are plain memory, and nobody needs to
//! hear what becomes of it.
use crate::memory::{Listener, Section};
use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc, VirtualFree};

pub const LISTENER: Listener =
    Listener { reserved: |_| {}, committed: |_| {}, taken_away: |_| {}, make_section, section_freed, view_mapped: |_, _, _| {} };

fn make_section(byte_count: u64) -> Option<Section> {
    // SAFETY: new memory where Windows likes.
    let at = unsafe { VirtualAlloc(std::ptr::null(), byte_count as usize, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) } as u64;
    (at != 0).then_some(Section { handle: at, at })
}

fn section_freed(handle: u64) {
    // SAFETY: `make_section` gave it, and no view of it stands.
    unsafe { VirtualFree(handle as *mut _, 0, MEM_RELEASE) };
}

/// The bytes of the Metal library a program of the console becomes; 0 where it does not.
///
/// # Safety
/// `container` is `byte_count` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn ConvertAProgram(container: *const u8, byte_count: usize) -> usize {
    use crate::shader_conversion::{converter::Target, part::Part};
    const APPLE_9: Target = Target { converter: 0, gpu_family: 1009 };
    // SAFETY: as the caller says.
    let part = Part::Alone(unsafe { std::slice::from_raw_parts(container, byte_count) }.into());
    let programs = part.translated(APPLE_9).map_err(Into::into).and_then(|stages| part.converted(stages, APPLE_9));
    match programs {
        Ok(programs) => programs.iter().map(|program| program.library_byte_count()).sum(),
        Err(why) => {
            eprintln!("host: {why}");
            0
        }
    }
}
