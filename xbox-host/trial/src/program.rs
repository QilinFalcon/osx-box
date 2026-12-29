//! What the loader does for a program: its base, its thread variables, its exception tables.
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;

#[link(name = "trial_by_number", kind = "raw-dylib")]
unsafe extern "system" {
    #[link_ordinal(1)]
    fn memory_by_number(byte_count: usize, attributes: u64) -> *mut u8;
}

unsafe extern "C" {
    fn index_of_the_thread_variables() -> i32;
    fn variable_of_this_thread() -> *mut i32;
    fn a_wait_for_a_line_ends() -> i32;
    fn a_line_is_cleared() -> i32;
    fn the_picture_is_as_asked() -> i32;
    fn functions_are_taken_and_go_on() -> i32;
    fn things_are_found_and_the_table_is_emptied() -> i32;
    fn eight_bits_put_at_16(into: u64, bits: u64) -> u64;
    fn a_fault_is_caught() -> i32;
    fn call_nowhere();
    fn a_stop_is_caught(why: *const std::ffi::c_char) -> i32;
}

const FIRST_VALUE: i32 = 77;

/// What the host has left of the stop, of a call to where no code can be, and of the fault
/// before them.
fn stops_are_written_down() -> bool {
    // SAFETY: the function takes a text.
    let is_caught = unsafe { a_stop_is_caught(c"why the trial stops".as_ptr()) } == 1;
    // SAFETY: it catches its fault.
    unsafe { call_nowhere() };
    let folder = std::env::var_os("HOST_OWN_FOLDER").map(|folder| std::path::PathBuf::from(folder).join("stops"));
    let records = folder.and_then(|folder| std::fs::read_dir(folder).ok()).into_iter().flatten().flatten();
    let records: Vec<String> = records.filter_map(|record| std::fs::read_to_string(record.path()).ok()).collect();
    let has_the_text = records.iter().any(|record| record.contains("why the trial stops"));
    let is_whole = |what: &str| {
        let of_it = records.iter().filter(|record| record.contains(what));
        let is_whole = |record: &String| {
            let callers = record.split("\ncallers\n").nth(1).unwrap_or_default();
            record.contains("trial_by_number.dll!#1(10,") && callers.lines().count() > 3
        };
        of_it.map(is_whole).collect::<Vec<_>>() == [true]
    };
    is_caught && has_the_text && records.len() == 3 && is_whole("(a stop the program put there") && is_whole("in 10000000145cb (no module)")
}

pub fn checks() -> [(&'static str, bool); 12] {
    // SAFETY: no name asks for the program's own module; the functions of `program.c` take
    // nothing, and each thread uses its own variable.
    unsafe {
        let base = GetModuleHandleW(std::ptr::null()) as u64;
        variable_of_this_thread().write(1);
        let of_another = std::thread::spawn(|| variable_of_this_thread().read()).join();
        [
            ("the program lies at the base it prefers", base == 0x1_4000_0000),
            ("the program's thread variables have index 0", index_of_the_thread_variables() == 0),
            ("a new thread has variables of its own", of_another.ok() == Some(FIRST_VALUE)),
            ("a function is found by its number", !memory_by_number(16, 0).is_null()),
            ("a wait for a line of memory comes back", a_wait_for_a_line_ends() == 1),
            ("a line of memory is cleared and no more", a_line_is_cleared() == 1),
            ("the picture has the size asked for", the_picture_is_as_asked() == 1),
            ("functions of the game are led to the host and go on", functions_are_taken_and_go_on() == 1),
            ("drawn things are found, and their table is emptied", things_are_found_and_the_table_is_emptied() == 1),
            ("bits are put into the middle of a word", eight_bits_put_at_16(0x1111_1111_1111_1111, 0xabcd) == 0x1111_1111_11cd_1111),
            ("a fault is caught by the program's tables", a_fault_is_caught() == 1),
            ("a stop leaves behind where, why and the calls before it", stops_are_written_down()),
        ]
    }
}
