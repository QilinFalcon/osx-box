//! What a pass of the layer does for a context before its command, as every dispatch and draw
//! function of the game does before its flush: where a context keeps what such a function
//! looks at, the functions of the game that are still called for it (none of them is the
//! list's), and the barriers a context has gathered.
//!
//! Read in the game's code (`docs/graphics-interface/layer-spec.md` sections 79 to 81): each of these functions
//! opens a list if the context has none; on a graphics context spreads the changes noted
//! together into two kept words; calls the context's owner back when a change it wants to hear
//! of is noted; and then flushes.
use super::answering::{LocatedGame, NotRouted};
use crate::reading::barrier_block::{self, BarrierBlockLayout, GatheredBarriers};
use crate::sga::ContextKind;
use std::sync::atomic::{AtomicU32, Ordering};

type ListBlockFunction = unsafe extern "system" fn(list_block: usize);
type TableAllocateFunction = unsafe extern "system" fn(list_block: usize, table: *mut u64, slot_count: u32);
type TableFillFunction = unsafe extern "system" fn(context: usize, layout: usize, table: u64);
type ChangeCallback = unsafe extern "system" fn(context: usize, changed: u64, argument: u64);

pub(super) const KEPT_WORD_COUNT: usize = 2;
/// The kept word the flush of a draw goes by.
pub(super) const DRAW_KEPT_WORD: usize = 0;
/// The kept word the compute flush goes by.
pub(super) const COMPUTE_KEPT_WORD: usize = 1;

/// On a graphics context changes are first noted in one word for draws and dispatches
/// together. A dispatch or draw function spreads that word into two words kept beside it, one
/// for the draws and one for the dispatches, and clears it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Spread {
    noted_together_in_context: usize,
    /// The address of the two masks, one for each kept word.
    masks: usize,
    kept_words_in_context: usize,
}

impl Spread {
    /// The kept words as the game's function would leave them.
    ///
    /// # Safety
    /// `context` must be a live graphics context, and the masks those of the mapped image.
    pub(super) unsafe fn kept_words_after(&self, context: usize) -> [u64; KEPT_WORD_COUNT] {
        // SAFETY: word places inside the caller's live context, and two words of the image.
        unsafe {
            let noted = self.noted_together(context);
            let kept = (context + self.kept_words_in_context) as *const u64;
            let masks = self.masks as *const u64;
            std::array::from_fn(|index| kept.add(index).read_unaligned() | (noted & masks.add(index).read_unaligned()))
        }
    }

    /// # Safety
    /// As `kept_words_after`; the context is written to.
    pub(super) unsafe fn carry_out(&self, context: usize) -> [u64; KEPT_WORD_COUNT] {
        // SAFETY: passed on from the caller; the same word places, written.
        unsafe {
            let kept_words = self.kept_words_after(context);
            for (index, word) in kept_words.into_iter().enumerate() {
                self.set_kept_word(context, index, word);
            }
            self.set_noted_together(context, 0);
            kept_words
        }
    }

    /// # Safety
    /// `context` must be a live graphics context.
    pub(super) unsafe fn noted_together(&self, context: usize) -> u64 {
        // SAFETY: a word place inside the caller's live context.
        unsafe { ((context + self.noted_together_in_context) as *const u64).read_unaligned() }
    }

    /// # Safety
    /// As `noted_together`; the context is written to.
    pub(super) unsafe fn set_noted_together(&self, context: usize, noted: u64) {
        // SAFETY: a word place inside the caller's live context.
        unsafe { ((context + self.noted_together_in_context) as *mut u64).write_unaligned(noted) }
    }

    /// # Safety
    /// As `noted_together`; the context is written to.
    pub(super) unsafe fn set_kept_word(&self, context: usize, index: usize, word: u64) {
        debug_assert!(index < KEPT_WORD_COUNT);
        // SAFETY: a word place inside the caller's live context.
        unsafe {
            ((context + self.kept_words_in_context) as *mut u64)
                .add(index)
                .write_unaligned(word)
        }
    }
}

/// Where a context keeps what a dispatch or draw function looks at before it flushes. From
/// discovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct OpeningPlaces {
    list_in_context: usize,
    list_block_in_context: usize,
    /// Changes the owner of the context is called back for.
    changes_called_back: u64,
    callback_in_context: usize,
    callback_argument_in_context: usize,
    /// A pointer to a counter that is raised by the step while the callback runs.
    callback_counter_in_context: usize,
    callback_counter_step: u32,
}

/// The functions of the game a pass of ours still calls; none of them is the list's.
#[derive(Clone, Copy)]
struct GamesFunctions {
    list_open: ListBlockFunction,
    table_allocate: TableAllocateFunction,
    table_fill: TableFillFunction,
    send_gathered_barriers: ListBlockFunction,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotOwn {
    Game(NotRouted),
    BarrierBlock(barrier_block::LayoutError),
    /// The block the game gathers its barriers in is not the one it opens its list on.
    BarrierBlockNotTheListBlock,
    FieldOutOfRange {
        field: &'static str,
    },
    /// The word the compute flush goes by is not the second of the two kept words.
    KeptWordsNotAsRead,
}

pub(super) struct GamesContext {
    opening: OpeningPlaces,
    spread: Option<Spread>,
    games: GamesFunctions,
    barrier_block: BarrierBlockLayout,
    slot_count_in_layout: usize,
    /// The address of the word the game adds to every table it hands to its list.
    table_heap_start: usize,
    /// The word a context notes in what its compute flush still has to bring.
    compute_changes_in_context: usize,
}

/// A field of a kind of context as a place, by the name discovery knows it by.
pub(super) fn place_of(kind: ContextKind, game: &LocatedGame<'_>, name: &'static str) -> Result<usize, NotOwn> {
    usize::try_from(known_of(kind, game, name)?).map_err(|_| NotOwn::FieldOutOfRange { field: name })
}

pub(super) fn known_of(kind: ContextKind, game: &LocatedGame<'_>, name: &'static str) -> Result<i64, NotOwn> {
    game.field(&kind.name_of_its_own(name)).ok_or_else(|| {
        NotOwn::Game(NotRouted::FieldNotKnown {
            name: kind.name_of_its_own(name),
        })
    })
}

impl GamesContext {
    /// # Safety
    /// `game` must be the running game's image with its code in place.
    pub(super) unsafe fn new(kind: ContextKind, game: &LocatedGame<'_>) -> Result<Self, NotOwn> {
        let known = |name: &'static str| known_of(kind, game, name);
        let place = |name: &'static str| place_of(kind, game, name);
        let code = |name: &'static str| game.code_address(&kind.name_of_its_own(name)).map_err(NotOwn::Game);
        let spread = match kind {
            ContextKind::Async => None,
            ContextKind::Graphics => {
                let kept_words_in_context = place("opening_kept_words")?;
                if kept_words_in_context + COMPUTE_KEPT_WORD * size_of::<u64>() != place("compute_dirty")? {
                    return Err(NotOwn::KeptWordsNotAsRead);
                }
                Some(Spread {
                    noted_together_in_context: place("opening_noted_together")?,
                    masks: game.base + place("opening_spread_masks")?,
                    kept_words_in_context,
                })
            }
        };
        let opening = OpeningPlaces {
            list_in_context: place("list")?,
            list_block_in_context: place("list_block")?,
            changes_called_back: known("callback_changes")? as u64,
            callback_in_context: place("callback")?,
            callback_argument_in_context: place("callback_argument")?,
            callback_counter_in_context: place("callback_counter")?,
            callback_counter_step: u32::try_from(known("callback_counter_step")?).map_err(|_| NotOwn::FieldOutOfRange {
                field: "callback_counter_step",
            })?,
        };
        // SAFETY: the addresses of functions discovery located in this image by their code;
        // their arguments were read in the code that calls them.
        let games = unsafe {
            GamesFunctions {
                list_open: std::mem::transmute::<usize, ListBlockFunction>(code("list_open")?),
                table_allocate: std::mem::transmute::<usize, TableAllocateFunction>(code("table_allocate")?),
                table_fill: std::mem::transmute::<usize, TableFillFunction>(code("table_fill")?),
                send_gathered_barriers: std::mem::transmute::<usize, ListBlockFunction>(code("flush_pending_barriers")?),
            }
        };
        if place("barrier_block")? != opening.list_block_in_context {
            return Err(NotOwn::BarrierBlockNotTheListBlock);
        }
        Ok(Self {
            barrier_block: BarrierBlockLayout::from_fields(|name| game.field(&kind.name_of_its_own(name))).map_err(NotOwn::BarrierBlock)?,
            opening,
            spread,
            games,
            slot_count_in_layout: place("layout_slot_count")?,
            table_heap_start: game.base + place("table_heap_start")?,
            compute_changes_in_context: place("compute_dirty")?,
        })
    }

    /// The context a list block belongs to: the block stands inside its context.
    pub(super) fn context_of_list_block(&self, block: usize) -> usize {
        block.wrapping_sub(self.opening.list_block_in_context)
    }

    /// The spread of a graphics context; an async context has none.
    pub(super) fn spread(&self) -> Option<&Spread> {
        self.spread.as_ref()
    }

    /// # Safety
    /// `context` must be a live context of this kind, read on the thread that records into it.
    unsafe fn context_word(&self, context: usize, place: usize) -> u64 {
        // SAFETY: a word place inside the caller's live context.
        unsafe { ((context + place) as *const u64).read_unaligned() }
    }

    /// The list `context` has open, by its object; nothing if it has none.
    ///
    /// # Safety
    /// As `context_word`.
    pub(super) unsafe fn open_list(&self, context: usize) -> Option<usize> {
        // SAFETY: passed on from the caller.
        match unsafe { self.context_word(context, self.opening.list_in_context) } {
            0 => None,
            list => Some(list as usize),
        }
    }

    /// The list of `context`, opened by the game's function for it if the context has none.
    ///
    /// # Safety
    /// As `context_word`, in the image discovery ran on.
    pub(super) unsafe fn list_opened_if_none(&self, context: usize) -> usize {
        // SAFETY: passed on from the caller; the function is called as the game's own code calls it.
        unsafe {
            if self.open_list(context).is_none() {
                (self.games.list_open)(context + self.opening.list_block_in_context);
            }
            self.context_word(context, self.opening.list_in_context) as usize
        }
    }

    /// Whether a function of the game would call the context's owner back for these changes.
    ///
    /// # Safety
    /// As `context_word`.
    pub(super) unsafe fn owner_is_called_back_for(&self, context: usize, changed: u64) -> bool {
        // SAFETY: passed on from the caller.
        changed & self.opening.changes_called_back != 0 && unsafe { self.context_word(context, self.opening.callback_in_context) } != 0
    }

    /// Calls the context's owner back as the game's functions do, with the counter raised around it.
    ///
    /// # Safety
    /// As `list_opened_if_none`, with `owner_is_called_back_for` true for `changed`.
    pub(super) unsafe fn call_the_owner_back(&self, context: usize, changed: u64) {
        let opening = &self.opening;
        // SAFETY: passed on from the caller; the counter is the one the game's code raises, and
        // the callback is called with the arguments the game's code gives it.
        unsafe {
            let callback = self.context_word(context, opening.callback_in_context);
            let counter = &*(self.context_word(context, opening.callback_counter_in_context) as *const AtomicU32);
            counter.fetch_add(opening.callback_counter_step, Ordering::SeqCst);
            let argument = self.context_word(context, opening.callback_argument_in_context);
            std::mem::transmute::<usize, ChangeCallback>(callback as usize)(context, changed, argument);
            counter.fetch_sub(opening.callback_counter_step, Ordering::SeqCst);
        }
    }

    /// A new table for `layout`, handed out and filled by the game's two functions for it:
    /// where its records are in memory, and the word the table is named with.
    ///
    /// # Safety
    /// As `list_opened_if_none`, with `layout` a layout of the program bound in `context`.
    pub(super) unsafe fn new_filled_table_and_its_records(&self, context: usize, layout: usize) -> (usize, u64) {
        let mut table = 0u64;
        // SAFETY: the two functions are called as the game's flushes call them, and the heap's
        // start is a word of the mapped image.
        unsafe {
            let slot_count = ((layout + self.slot_count_in_layout) as *const u16).read_unaligned();
            (self.games.table_allocate)(context + self.opening.list_block_in_context, &mut table, u32::from(slot_count));
            (self.games.table_fill)(context, layout, table);
            (
                table as usize,
                table.wrapping_add((self.table_heap_start as *const u64).read_unaligned()),
            )
        }
    }

    /// What the context notes that its compute flush still has to bring.
    ///
    /// # Safety
    /// As `context_word`.
    pub(super) unsafe fn compute_changes(&self, context: usize) -> u64 {
        // SAFETY: passed on from the caller.
        unsafe { self.context_word(context, self.compute_changes_in_context) }
    }

    /// The barriers the context has gathered and not sent, counted.
    ///
    /// # Safety
    /// As `context_word`.
    pub(super) unsafe fn gathered_barriers(&self, context: usize) -> GatheredBarriers {
        // SAFETY: passed on from the caller; the layout was read from this image.
        unsafe { barrier_block::gathered(context + self.opening.list_block_in_context, &self.barrier_block) }
    }

    /// The game's own function sends the barriers the context has gathered to the list the
    /// context has open, as the game's draw functions and flushes call it; with none gathered
    /// it does nothing. The host records them as it records every barrier of the game.
    ///
    /// # Safety
    /// As `context_word`, in the image discovery ran on, with a list open for the context.
    pub(super) unsafe fn send_gathered_barriers(&self, context: usize) {
        // SAFETY: passed on from the caller; the function is called as the game's own code calls it.
        unsafe { (self.games.send_gathered_barriers)(context + self.opening.list_block_in_context) }
    }
}
