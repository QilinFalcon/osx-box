//! Takes calls over at a seam, hands them back, and keeps the way into the game's own code.
//!
//! A seam is a place where calls into a piece of sga pass: an entry of a method table, or the
//! start of a function. Installing a seam writes one aligned 8-byte word of the game's memory,
//! atomically, and that word is not touched again until `undo`. From then on calls pass through a
//! gate in our own memory: it jumps through a cell, and counts the call first if the take-over
//! was asked to count (a diagnostic: the count is a locked write to memory every thread shares,
//! and the game calls some of these functions tens of millions of times a minute). Where calls go is
//! changed by storing an address in that cell, so switching between the game's code and ours
//! never rewrites code a thread may be running.
//!
//! This module knows nothing about sga or about how seams are found.

mod encode;
pub mod memory;
pub mod prologue;

use encode::{
    COUNT_CALL_BYTE_COUNT, JUMP_RELATIVE_BYTE_COUNT, JUMP_THROUGH_CELL_BYTE_COUNT, JUMP_TO_ABSOLUTE_BYTE_COUNT,
    NOTE_RETURN_ADDRESS_BYTE_COUNT, OutOfReach,
};
use memory::{MemoryError, ProcessMemory};
use prologue::{PrologueError, movable_prologue_byte_count};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

/// The word of the game's memory a seam replaces.
const PATCH_WORD_BYTE_COUNT: usize = 8;
/// Room for one gate: count, note of the return address, jump through the cell, moved
/// instructions, jump back.
const GATE_CODE_BYTE_COUNT: usize = 80;
/// The longest gate has the count and the note; a moved prologue must fit behind them.
const LONGEST_MOVABLE_PROLOGUE_BYTE_COUNT: usize = GATE_CODE_BYTE_COUNT
    - COUNT_CALL_BYTE_COUNT
    - NOTE_RETURN_ADDRESS_BYTE_COUNT
    - JUMP_THROUGH_CELL_BYTE_COUNT
    - JUMP_TO_ABSOLUTE_BYTE_COUNT;

/// A word each thread has for itself, which x86-64 code reaches through `gs` at this
/// displacement. Whoever makes one knows how the same thread reads it back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThreadWord {
    pub gs_displacement: u32,
}

/// Whether the gates count the calls that pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallCounting {
    Counted,
    NotCounted,
}

/// What a gate reads while the game runs.
#[repr(C)]
struct GateCells {
    call_count: AtomicU64,
    /// Where calls through the gate go.
    route: AtomicUsize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeamPlace {
    /// A pointer in a method table.
    TableEntry { entry_address: usize },
    /// The first instructions of a function.
    FunctionEntry { code_address: usize, function_byte_count: usize },
}

#[derive(Debug, PartialEq, Eq)]
pub enum TakeoverError {
    NoMemoryNear {
        address: usize,
    },
    /// More seams than the take-over was made for.
    NoGateLeft,
    /// The word to replace does not lie on an 8-byte boundary, so it cannot be replaced atomically.
    NotAligned {
        address: usize,
    },
    Prologue(PrologueError),
    ProloguePastGate {
        moved_byte_count: usize,
    },
    OutOfReach,
    Memory(MemoryError),
    NameTaken {
        name: String,
    },
}

impl From<OutOfReach> for TakeoverError {
    fn from(_: OutOfReach) -> Self {
        TakeoverError::OutOfReach
    }
}

impl From<MemoryError> for TakeoverError {
    fn from(error: MemoryError) -> Self {
        TakeoverError::Memory(error)
    }
}

impl From<PrologueError> for TakeoverError {
    fn from(error: PrologueError) -> Self {
        TakeoverError::Prologue(error)
    }
}

/// An installed seam.
pub struct Seam {
    name: String,
    place: SeamPlace,
    cells: &'static GateCells,
    call_counting: CallCounting,
    /// Calling this address runs the game's own code for this seam.
    original: usize,
    patch_address: usize,
    saved_word: u64,
    installed_word: u64,
}

impl Seam {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn place(&self) -> SeamPlace {
        self.place
    }

    /// The address to call for the game's own code, whatever the route is.
    pub fn original(&self) -> usize {
        self.original
    }

    /// From now on calls go to `replacement`, which must take the arguments the game's code takes.
    pub fn route_to(&self, replacement: usize) {
        self.cells.route.store(replacement, Ordering::Release);
    }

    pub fn route_to_original(&self) {
        self.route_to(self.original);
    }

    pub fn is_routed_to_original(&self) -> bool {
        self.cells.route.load(Ordering::Acquire) == self.original
    }

    /// How many calls passed, if the take-over counts them.
    pub fn call_count(&self) -> Option<u64> {
        (self.call_counting == CallCounting::Counted).then(|| self.cells.call_count.load(Ordering::Relaxed))
    }
}

/// What `undo` did with the game's memory.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct UndoReport {
    pub restored_count: usize,
    /// Seams whose word was changed by someone else since: left as found, routed to the original.
    pub changed_by_others: Vec<String>,
}

pub struct Takeover<Memory: ProcessMemory> {
    memory: Memory,
    arena_address: usize,
    gate_capacity: usize,
    call_counting: CallCounting,
    return_address_note: Option<ThreadWord>,
    seams: Vec<Seam>,
}

/// Whether the word at `address` can be replaced in one store: what `install` asks of the
/// place of every seam before it writes anything.
pub fn word_can_be_replaced(address: usize) -> Result<(), TakeoverError> {
    if address % PATCH_WORD_BYTE_COUNT != 0 {
        return Err(TakeoverError::NotAligned { address });
    }
    Ok(())
}

/// How many bytes of the first instructions of `function`, which stands at `code_address`,
/// a seam there moves into its gate; or what `install` refuses of such a seam before it
/// writes anything: a first word that cannot be replaced in one store, a function shorter
/// than the jump, first instructions that cannot run elsewhere, a branch back into them, or
/// more of them than a gate has room for. Decided from the bytes and the address alone, so
/// that a file can be asked without the game running.
pub fn moved_for_a_function_seam(function: &[u8], code_address: usize) -> Result<usize, TakeoverError> {
    word_can_be_replaced(code_address)?;
    let moved_byte_count = movable_prologue_byte_count(function, code_address)?;
    if moved_byte_count > LONGEST_MOVABLE_PROLOGUE_BYTE_COUNT {
        return Err(TakeoverError::ProloguePastGate { moved_byte_count });
    }
    Ok(moved_byte_count)
}

fn patch_word(address: usize) -> &'static AtomicU64 {
    // SAFETY: callers pass an aligned address of mapped memory that lives as long as the process (the game's image).
    unsafe { &*(address as *const AtomicU64) }
}

impl<Memory: ProcessMemory> Takeover<Memory> {
    /// Prepares room for `gate_capacity` seams near `near_address` (the game's code).
    pub fn new(memory: Memory, near_address: usize, gate_capacity: usize, call_counting: CallCounting) -> Result<Self, TakeoverError> {
        let arena_byte_count = gate_capacity * (GATE_CODE_BYTE_COUNT + size_of::<GateCells>());
        let arena_address = memory
            .allocate_near(near_address, arena_byte_count)
            .ok_or(TakeoverError::NoMemoryNear { address: near_address })?;
        Ok(Self {
            memory,
            arena_address,
            gate_capacity,
            call_counting,
            return_address_note: None,
            seams: Vec::new(),
        })
    }

    /// The gates of seams installed from now on write where the call they pass returns to into
    /// `word`: a replacement reads there, on its own thread and before it calls anything of the
    /// game, which place of the game's code called it.
    pub fn note_return_addresses_in(&mut self, word: ThreadWord) {
        self.return_address_note = Some(word);
    }

    pub fn seams(&self) -> &[Seam] {
        &self.seams
    }

    pub fn seam(&self, name: &str) -> Option<&Seam> {
        self.seams.iter().find(|seam| seam.name == name)
    }

    fn gate_address(&self, gate_index: usize) -> usize {
        self.arena_address + gate_index * GATE_CODE_BYTE_COUNT
    }

    fn cells(&self, gate_index: usize) -> &'static GateCells {
        let address = self.arena_address + self.gate_capacity * GATE_CODE_BYTE_COUNT + gate_index * size_of::<GateCells>();
        // SAFETY: inside the arena, which is zeroed, aligned for 8-byte cells, and never freed.
        unsafe { &*(address as *const GateCells) }
    }

    /// Writes a gate and returns the address to call for the game's own code.
    fn write_gate(&self, gate_index: usize, place: SeamPlace) -> Result<usize, TakeoverError> {
        let gate_address = self.gate_address(gate_index);
        let cells = self.cells(gate_index);
        let mut code = Vec::with_capacity(GATE_CODE_BYTE_COUNT);
        if self.call_counting == CallCounting::Counted {
            code.extend(encode::count_call(gate_address, &raw const cells.call_count as usize)?);
        }
        if let Some(word) = self.return_address_note {
            code.extend(encode::note_return_address(word.gs_displacement));
        }
        code.extend(encode::jump_through_cell(
            gate_address + code.len(),
            &raw const cells.route as usize,
        )?);
        let resume_address = gate_address + code.len();
        let original = match place {
            SeamPlace::TableEntry { entry_address } => patch_word(entry_address).load(Ordering::Acquire) as usize,
            SeamPlace::FunctionEntry {
                code_address,
                function_byte_count,
            } => {
                // SAFETY: the caller of `install` guarantees that this is the function's code.
                let function = unsafe { std::slice::from_raw_parts(code_address as *const u8, function_byte_count) };
                let moved_byte_count = moved_for_a_function_seam(function, code_address)?;
                code.extend(&function[..moved_byte_count]);
                code.extend(encode::jump_to_absolute(code_address + moved_byte_count));
                resume_address
            }
        };
        // SAFETY: the gate's slot lies inside the arena and nothing runs it before the seam is installed.
        unsafe { std::ptr::copy_nonoverlapping(code.as_ptr(), gate_address as *mut u8, code.len()) };
        cells.route.store(original, Ordering::Release);
        Ok(original)
    }

    /// Installs a seam. Calls keep going to the game's code until the seam is routed elsewhere.
    ///
    /// # Safety
    /// `place` must really be what it says: a method table entry, or the start of a function of
    /// `function_byte_count` bytes, in memory that stays mapped. No thread may be executing the
    /// first instructions of that function at this moment.
    pub unsafe fn install(&mut self, name: &str, place: SeamPlace) -> Result<&Seam, TakeoverError> {
        if self.seam(name).is_some() {
            return Err(TakeoverError::NameTaken { name: name.to_string() });
        }
        let gate_index = self.seams.len();
        if gate_index >= self.gate_capacity {
            return Err(TakeoverError::NoGateLeft);
        }
        let patch_address = match place {
            SeamPlace::TableEntry { entry_address } => entry_address,
            SeamPlace::FunctionEntry { code_address, .. } => code_address,
        };
        word_can_be_replaced(patch_address)?;
        let original = self.write_gate(gate_index, place)?;
        let gate_address = self.gate_address(gate_index);
        let saved_word = patch_word(patch_address).load(Ordering::Acquire);
        let installed_word = match place {
            SeamPlace::TableEntry { .. } => gate_address as u64,
            SeamPlace::FunctionEntry { .. } => {
                let mut bytes = saved_word.to_le_bytes();
                bytes[..JUMP_RELATIVE_BYTE_COUNT].copy_from_slice(&encode::jump_relative(patch_address, gate_address)?);
                u64::from_le_bytes(bytes)
            }
        };
        // SAFETY: the caller guarantees the word is mapped; the store is one aligned 8-byte write.
        unsafe {
            self.memory.write_protected(patch_address, PATCH_WORD_BYTE_COUNT, &mut || {
                patch_word(patch_address).store(installed_word, Ordering::Release)
            })?
        };
        self.seams.push(Seam {
            name: name.to_string(),
            place,
            cells: self.cells(gate_index),
            call_counting: self.call_counting,
            original,
            patch_address,
            saved_word,
            installed_word,
        });
        Ok(self.seams.last().expect("just pushed"))
    }

    /// Routes every seam to the game's code and puts the game's memory back as it was.
    /// The gates stay in memory, because a thread may still be inside one.
    pub fn undo(&mut self) -> Result<UndoReport, TakeoverError> {
        let mut report = UndoReport::default();
        for seam in std::mem::take(&mut self.seams) {
            seam.route_to_original();
            let word = patch_word(seam.patch_address);
            let mut restored = false;
            let mut restore = || {
                restored = word
                    .compare_exchange(seam.installed_word, seam.saved_word, Ordering::AcqRel, Ordering::Acquire)
                    .is_ok()
            };
            // SAFETY: the same word `install` wrote.
            unsafe {
                self.memory
                    .write_protected(seam.patch_address, PATCH_WORD_BYTE_COUNT, &mut restore)?
            };
            if restored {
                report.restored_count += 1;
            } else {
                report.changed_by_others.push(seam.name);
            }
        }
        Ok(report)
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests;
