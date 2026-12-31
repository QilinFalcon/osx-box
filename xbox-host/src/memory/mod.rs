//! The game's memory: what the module `xmem` of the console answers.
//!
//! The rules are in `kinds` (what the numbers of a call mean) and `physical_pages` (which page
//! of the console is where). `edge` is what touches Windows and the process.
pub mod history;
pub mod kinds;
pub mod physical_pages;

#[cfg(windows)]
pub mod edge;

use light_packs::Lies;

/// Bytes of the game's address space.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bytes {
    pub at: u64,
    pub count: u64,
}

/// Pages for the game to map, whose bytes the GPU can read too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Section {
    pub handle: u64,
    /// Where the pages are in this process already.
    pub at: u64,
}

/// Who has to know what becomes of the game's memory: the layer. Each is told inside the
/// game's own call.
#[derive(Clone, Copy, Debug)]
pub struct Listener {
    /// Addresses without pages, which the game shows physical pages at.
    pub reserved: fn(Bytes),
    pub committed: fn(Bytes),
    /// Before the bytes go. Not for pages that others take the place of: `view_mapped` says that.
    pub taken_away: fn(Bytes),
    /// Makes a section of so many bytes, or says there is none.
    pub make_section: fn(u64) -> Option<Section>,
    /// No view of it stands any more.
    pub section_freed: fn(handle: u64),
    pub view_mapped: fn(view: Bytes, handle: u64, offset: u64),
    /// Bytes of a file are about to be put there, by a thread that may be kept waiting.
    pub about_to_bring: fn(Bytes),
    /// They have come.
    pub brought: fn(Bytes, Lies),
}
