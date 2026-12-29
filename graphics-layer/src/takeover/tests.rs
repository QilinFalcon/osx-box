use super::memory::mac_test_memory::MacTestMemory;
use super::*;

const GAME_BYTE_COUNT: usize = 0x1000;
const FUNCTION_OFFSET: usize = 0x100;
const SECOND_FUNCTION_OFFSET: usize = 0x140;
const TABLE_OFFSET: usize = 0x800;
/// `mov rax, rcx; add rax, 1; ret`: the first argument plus one, in the calling convention of the game.
const ADD_ONE: [u8; 8] = [0x48, 0x89, 0xc8, 0x48, 0x83, 0xc0, 0x01, 0xc3];
/// `lea rax, [rcx + rcx]; add rax, 0; ret`: twice the first argument.
const DOUBLE: [u8; 9] = [0x48, 0x8d, 0x04, 0x09, 0x48, 0x83, 0xc0, 0x00, 0xc3];

/// A stand-in for the game: two functions and a method table with one entry.
struct FakeGame {
    address: usize,
}

impl FakeGame {
    fn new() -> Self {
        let address = MacTestMemory.allocate(GAME_BYTE_COUNT);
        let game = Self { address };
        game.write(FUNCTION_OFFSET, &ADD_ONE);
        game.write(SECOND_FUNCTION_OFFSET, &DOUBLE);
        game.write(TABLE_OFFSET, &(game.address + FUNCTION_OFFSET).to_le_bytes());
        game
    }

    fn write(&self, offset: usize, bytes: &[u8]) {
        // SAFETY: inside the mapping made in `new`.
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), (self.address + offset) as *mut u8, bytes.len()) };
    }

    fn read(&self, offset: usize, byte_count: usize) -> Vec<u8> {
        // SAFETY: inside the mapping made in `new`.
        unsafe { std::slice::from_raw_parts((self.address + offset) as *const u8, byte_count) }.to_vec()
    }

    fn function_place(&self) -> SeamPlace {
        SeamPlace::FunctionEntry {
            code_address: self.address + FUNCTION_OFFSET,
            function_byte_count: ADD_ONE.len(),
        }
    }

    fn table_place(&self) -> SeamPlace {
        SeamPlace::TableEntry {
            entry_address: self.address + TABLE_OFFSET,
        }
    }

    fn takeover(&self, gate_capacity: usize) -> Takeover<MacTestMemory> {
        Takeover::new(MacTestMemory, self.address, gate_capacity, CallCounting::Counted).unwrap()
    }
}

#[test]
fn a_function_seam_replaces_one_word_and_undo_puts_it_back() {
    let game = FakeGame::new();
    let mut takeover = game.takeover(4);
    let before = game.read(FUNCTION_OFFSET, 16);
    // SAFETY: the place is the fake game's function and nothing is running it.
    unsafe { takeover.install("add_one", game.function_place()) }.unwrap();
    let after = game.read(FUNCTION_OFFSET, 16);
    assert_eq!(after[0], 0xe9, "a relative jump");
    assert_eq!(after[5..], before[5..], "nothing behind the jump is touched");
    assert_eq!(
        takeover.undo(),
        Ok(UndoReport {
            restored_count: 1,
            changed_by_others: Vec::new()
        })
    );
    assert_eq!(game.read(FUNCTION_OFFSET, 16), before);
}

#[test]
fn a_table_seam_keeps_the_original_pointer_and_undo_puts_it_back() {
    let game = FakeGame::new();
    let mut takeover = game.takeover(4);
    let before = game.read(TABLE_OFFSET, 8);
    // SAFETY: the place is the fake game's table.
    let seam = unsafe { takeover.install("method", game.table_place()) }.unwrap();
    assert_eq!(seam.original(), game.address + FUNCTION_OFFSET);
    assert!(seam.is_routed_to_original());
    assert_ne!(game.read(TABLE_OFFSET, 8), before);
    takeover.undo().unwrap();
    assert_eq!(game.read(TABLE_OFFSET, 8), before);
}

#[test]
fn a_word_changed_by_someone_else_is_left_alone_at_undo() {
    let game = FakeGame::new();
    let mut takeover = game.takeover(4);
    // SAFETY: the place is the fake game's table.
    unsafe { takeover.install("method", game.table_place()) }.unwrap();
    game.write(TABLE_OFFSET, &0x1234u64.to_le_bytes());
    assert_eq!(
        takeover.undo(),
        Ok(UndoReport {
            restored_count: 0,
            changed_by_others: vec!["method".to_string()]
        })
    );
    assert_eq!(game.read(TABLE_OFFSET, 8), 0x1234u64.to_le_bytes());
}

#[test]
fn what_cannot_be_installed_safely_is_refused_and_nothing_is_written() {
    let game = FakeGame::new();
    let mut takeover = game.takeover(1);
    let before = game.read(0, GAME_BYTE_COUNT);
    let unaligned = SeamPlace::TableEntry {
        entry_address: game.address + TABLE_OFFSET + 4,
    };
    let too_short = SeamPlace::FunctionEntry {
        code_address: game.address + FUNCTION_OFFSET,
        function_byte_count: 3,
    };
    // SAFETY: both are refused before anything is read as code or written.
    unsafe {
        assert_eq!(
            takeover.install("unaligned", unaligned).err(),
            Some(TakeoverError::NotAligned {
                address: game.address + TABLE_OFFSET + 4
            })
        );
        assert_eq!(
            takeover.install("short", too_short).err(),
            Some(TakeoverError::Prologue(PrologueError::FunctionTooShort))
        );
    }
    assert_eq!(game.read(0, GAME_BYTE_COUNT), before);
    // SAFETY: the fake game's table and function.
    unsafe {
        takeover.install("method", game.table_place()).unwrap();
        assert_eq!(
            takeover.install("method", game.table_place()).err(),
            Some(TakeoverError::NameTaken { name: "method".into() })
        );
        assert_eq!(
            takeover.install("add_one", game.function_place()).err(),
            Some(TakeoverError::NoGateLeft)
        );
    }
}

#[test]
fn what_install_refuses_of_a_function_is_said_from_its_bytes_alone() {
    // Three instructions of two bytes (`mov eax, eax`) and a return.
    const FUNCTION: [u8; 7] = [0x89, 0xc0, 0x89, 0xc0, 0x89, 0xc0, 0xc3];
    const ALIGNED: usize = 0x1000;
    assert_eq!(
        moved_for_a_function_seam(&FUNCTION, ALIGNED),
        Ok(6),
        "whole instructions that hold the jump"
    );
    assert_eq!(
        moved_for_a_function_seam(&FUNCTION, ALIGNED + 4),
        Err(TakeoverError::NotAligned { address: ALIGNED + 4 })
    );
    assert_eq!(
        moved_for_a_function_seam(&FUNCTION[4..], ALIGNED),
        Err(TakeoverError::Prologue(PrologueError::FunctionTooShort))
    );
    assert_eq!(word_can_be_replaced(ALIGNED + 8), Ok(()));
}

/// The tests below run the fake game's code, so they need a processor that runs x86-64 (Rosetta does).
#[cfg(target_arch = "x86_64")]
mod running {
    use super::*;
    use std::sync::atomic::AtomicBool;

    type GameFunction = extern "win64" fn(u64) -> u64;

    fn as_function(address: usize) -> GameFunction {
        // SAFETY: every address passed here holds code with this signature.
        unsafe { std::mem::transmute::<usize, GameFunction>(address) }
    }

    extern "win64" fn times_ten(value: u64) -> u64 {
        value * 10
    }

    #[test]
    fn calls_are_counted_forwarded_taken_over_and_handed_back() {
        let game = FakeGame::new();
        let add_one = as_function(game.address + FUNCTION_OFFSET);
        assert_eq!(add_one(5), 6);
        let mut takeover = game.takeover(4);
        // SAFETY: the fake game's function; no other thread exists.
        let seam = unsafe { takeover.install("add_one", game.function_place()) }.unwrap();
        assert_eq!(add_one(5), 6, "forwarded to the moved instructions and the rest of the function");
        assert_eq!(seam.call_count(), Some(1));
        seam.route_to(times_ten as *const () as usize);
        assert_eq!(add_one(5), 50);
        assert_eq!(as_function(seam.original())(5), 6, "the way into the game's code stays open");
        seam.route_to_original();
        assert_eq!(add_one(5), 6);
        assert_eq!(seam.call_count(), Some(3));
        takeover.undo().unwrap();
        assert_eq!(add_one(5), 6);
    }

    #[test]
    fn a_gate_notes_where_its_call_returns_to() {
        use super::super::memory::mac_test_memory::MacThreadWord;
        use std::sync::OnceLock;
        static WORD: OnceLock<MacThreadWord> = OnceLock::new();
        extern "win64" fn the_note(_value: u64) -> u64 {
            WORD.get().expect("set before the call").read() as u64
        }
        #[inline(never)]
        fn call_from_one_place(function: GameFunction) -> u64 {
            function(0)
        }
        let game = FakeGame::new();
        let add_one = as_function(game.address + FUNCTION_OFFSET);
        let word = *WORD.get_or_init(MacThreadWord::allocate);
        let mut takeover = game.takeover(4);
        takeover.note_return_addresses_in(word.word());
        // SAFETY: the fake game's function; no other thread calls it.
        let seam = unsafe { takeover.install("add_one", game.function_place()) }.unwrap();
        assert_eq!(add_one(5), 6, "the note changes nothing for the game's code");
        seam.route_to(the_note as *const () as usize);
        let (first, again, elsewhere) = (call_from_one_place(add_one), call_from_one_place(add_one), add_one(0));
        assert_ne!(first, 0);
        assert_eq!(first, again, "one place of calling code, one return address");
        assert_ne!(first, elsewhere, "another place, another address");
        let place = call_from_one_place as *const () as u64;
        assert!((place..place + 256).contains(&first), "the address lies in the code that called");
    }

    #[test]
    fn a_take_over_that_does_not_count_forwards_and_routes_all_the_same() {
        let game = FakeGame::new();
        let add_one = as_function(game.address + FUNCTION_OFFSET);
        let mut takeover = Takeover::new(MacTestMemory, game.address, 4, CallCounting::NotCounted).unwrap();
        // SAFETY: the fake game's function; no other thread exists.
        let seam = unsafe { takeover.install("add_one", game.function_place()) }.unwrap();
        assert_eq!(add_one(5), 6);
        assert_eq!(seam.call_count(), None);
        seam.route_to(times_ten as *const () as usize);
        assert_eq!(add_one(5), 50);
        assert_eq!(as_function(seam.original())(5), 6);
        takeover.undo().unwrap();
        assert_eq!(add_one(5), 6);
    }

    #[test]
    fn a_table_seam_reaches_only_calls_through_the_table() {
        let game = FakeGame::new();
        let mut takeover = game.takeover(4);
        // SAFETY: the fake game's table.
        let seam = unsafe { takeover.install("method", game.table_place()) }.unwrap();
        seam.route_to(times_ten as *const () as usize);
        let through_table = as_function(usize::from_le_bytes(game.read(TABLE_OFFSET, 8).try_into().unwrap()));
        assert_eq!(through_table(5), 50);
        assert_eq!(
            as_function(game.address + FUNCTION_OFFSET)(5),
            6,
            "a direct call does not pass a table seam"
        );
        assert_eq!(seam.call_count(), Some(1));
    }

    #[test]
    fn routes_can_be_switched_while_other_threads_call() {
        const CALLER_COUNT: usize = 4;
        const SWITCH_COUNT: usize = 20_000;
        let game = FakeGame::new();
        let function_address = game.address + FUNCTION_OFFSET;
        let mut takeover = game.takeover(4);
        // SAFETY: the fake game's function; the callers start after this.
        let seam = unsafe { takeover.install("add_one", game.function_place()) }.unwrap();
        let stop = AtomicBool::new(false);
        let call_total = AtomicU64::new(0);
        std::thread::scope(|scope| {
            for _ in 0..CALLER_COUNT {
                scope.spawn(|| {
                    while !stop.load(Ordering::Relaxed) {
                        let answer = as_function(function_address)(5);
                        assert!(answer == 6 || answer == 50, "a call saw a half-made switch: {answer}");
                        call_total.fetch_add(1, Ordering::Relaxed);
                    }
                });
            }
            for switch in 0..SWITCH_COUNT {
                if switch % 2 == 0 {
                    seam.route_to(times_ten as *const () as usize)
                } else {
                    seam.route_to_original()
                }
            }
            stop.store(true, Ordering::Relaxed);
        });
        assert_eq!(
            seam.call_count(),
            Some(call_total.load(Ordering::Relaxed)),
            "every call was counted once"
        );
    }
}
