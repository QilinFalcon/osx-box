//! What the game is told when it configures the GPU's addresses, before it takes any memory
//! for graphics (the import `D3D12ConfigureVirtualMemoryX`): the range its graphics
//! addresses fall in. An address of the GPU is the address of the same bytes in the process
//! here, so the range is all the addresses a program of this process can have. What the game
//! says in the call sizes tables of the console that are not here.
use std::ffi::c_void;

const SUCCESS: i32 = 0;
const INVALID_ARGUMENT: i32 = 0x8007_0057_u32 as i32;

/// What the game hands in: three words it says, and the range it is told.
#[repr(C)]
struct Configuration {
    said_by_the_game: [u32; 3],
    lowest_address: u64,
    highest_address: u64,
}

const _: () = assert!(size_of::<Configuration>() == 0x20);

#[cfg(windows)]
fn addresses_of_a_program() -> (u64, u64) {
    /// The system's own record, as its header lays it out.
    #[repr(C)]
    struct SystemInformation {
        processor: u32,
        page_byte_count: u32,
        lowest_address: usize,
        highest_address: usize,
        rest: [usize; 3],
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetSystemInfo(information: *mut SystemInformation);
    }
    let mut information = SystemInformation {
        processor: 0,
        page_byte_count: 0,
        lowest_address: 0,
        highest_address: 0,
        rest: [0; 3],
    };
    // SAFETY: the system fills the record it is handed.
    unsafe { GetSystemInfo(&mut information) };
    (information.lowest_address as u64, information.highest_address as u64)
}

/// Where the tests run: the range Windows gives a program.
#[cfg(not(windows))]
fn addresses_of_a_program() -> (u64, u64) {
    (0x1_0000, 0x7FFF_FFFE_FFFF)
}

/// # Safety
/// The game's call: its configuration, or null.
pub unsafe extern "system" fn configure_virtual_memory(configuration: *mut c_void) -> i32 {
    // SAFETY: as the caller says.
    let Some(configuration) = (unsafe { configuration.cast::<Configuration>().as_mut() }) else {
        return INVALID_ARGUMENT;
    };
    (configuration.lowest_address, configuration.highest_address) = addresses_of_a_program();
    SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_game_is_told_the_range_and_what_it_said_stays() {
        let mut configuration = Configuration {
            said_by_the_game: [1, 2, 3],
            lowest_address: 0,
            highest_address: 0,
        };
        assert_eq!(
            unsafe { configure_virtual_memory(std::ptr::from_mut(&mut configuration).cast()) },
            SUCCESS
        );
        assert_eq!(configuration.said_by_the_game, [1, 2, 3]);
        assert!(configuration.lowest_address < configuration.highest_address);
        assert_eq!(unsafe { configure_virtual_memory(std::ptr::null_mut()) }, INVALID_ARGUMENT);
    }
}
