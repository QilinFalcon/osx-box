//! The place of a pass: where in the game's code the function that set a context's targets
//! last returns to (`crate::render::pass_boundary::TargetSetSite`). The seams on the
//! functions that set targets (`TARGET_FUNCTIONS`) note it, context by context; the game's
//! functions run as they are. The recorder of passes says with a draw it leaves out the
//! place of its pass (`super::render_pass`), and a dispatch left out is said with where its
//! call returns to (`super::dispatch_functions`).
//!
//! WRITTEN DOWN, NOT DERIVED: that none of the functions routed here takes more than eight
//! arguments, none a number with a fraction, that each gives back at most one word, and that
//! the context is the first argument. Read in the one build that was mapped; a function of
//! another shape is not located by discovery.
use super::answering::LocatedGame;
use crate::render::pass_boundary::{ContextPasses, TARGET_FUNCTIONS, TargetSetSite};
use crate::takeover::Seam;
use std::cell::RefCell;
use graphics_layer_metal::fast_hash::{Map as HashMap};
use std::sync::OnceLock;

/// Any of the functions routed here, with room for the most arguments one of them takes.
type EightWords = unsafe extern "system" fn(usize, usize, usize, usize, usize, usize, usize, usize) -> usize;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotFollowed {
    /// The gates do not note where a call returns to, so the places that set targets cannot be
    /// told apart.
    NoReturnAddresses,
    RoutedBefore,
    NotAFunctionThatSetsTargets,
}

struct Following {
    image_base: usize,
    returns_to: fn() -> usize,
}

static FOLLOWING: OnceLock<Following> = OnceLock::new();
static RETURN_ADDRESS_OF_THE_CALL: OnceLock<fn() -> usize> = OnceLock::new();
static TARGET_FUNCTION_CODE: [OnceLock<usize>; TARGET_FUNCTIONS.len()] = [const { OnceLock::new() }; TARGET_FUNCTIONS.len()];

thread_local! {
    /// By context: a context is recorded into by one thread at a time.
    static PASSES: RefCell<HashMap<usize, ContextPasses>> = RefCell::new(HashMap::default());
}

fn passes_of<Value>(context: usize, with: impl FnOnce(&mut ContextPasses) -> Value) -> Value {
    PASSES.with_borrow_mut(|passes| with(passes.entry(context).or_default()))
}

/// The gates of the seams note where each call returns to, and `read` gives the note of the
/// call the calling thread is in (`crate::takeover::Takeover::note_return_addresses_in`).
pub fn calls_note_where_they_return_to(read: fn() -> usize) {
    let _ = RETURN_ADDRESS_OF_THE_CALL.set(read);
}

/// From now on the places are followed, for the seams that are routed here.
pub fn follow(game: &LocatedGame<'_>) -> Result<(), NotFollowed> {
    if FOLLOWING.get().is_none() {
        let following = Following {
            image_base: game.base,
            returns_to: *RETURN_ADDRESS_OF_THE_CALL.get().ok_or(NotFollowed::NoReturnAddresses)?,
        };
        // Another seam may have set it meanwhile, from the same game.
        let _ = FOLLOWING.set(following);
    }
    Ok(())
}

/// The place of a pass that starts for `context` now. Nothing when the places are not
/// followed, or no function that sets targets was seen for the context.
pub(super) fn place_of_the_pass_that_starts_for(context: usize) -> Option<TargetSetSite> {
    FOLLOWING.get()?;
    passes_of(context, |passes| passes.site_of_targets())
}

/// The place of the pass that starts for `context` now as one word, for the frame book: where
/// it lies in the game's image; 0 where there is none.
pub(super) fn word_of_the_place_for(context: usize) -> u64 {
    place_of_the_pass_that_starts_for(context).map_or(0, |site| word_of_the_place_at(site.0))
}

/// The word of the frame book for a place of the game's code: where it lies in the game's image.
pub(super) fn word_of_the_place_at(address: usize) -> u64 {
    let image_base = FOLLOWING.get().map_or(0, |following| following.image_base);
    address.wrapping_sub(image_base) as u64
}

/// How a place of the game's code is said in a report: by where it lies in the game's image.
pub(super) fn place_at_said(address: usize) -> String {
    format!("+{:#x}", word_of_the_place_at(address))
}

/// Where the call of the game's that this thread's seam was entered by returns to. Good only
/// before anything of the game is called from the seam: an inner gate notes its own. Nothing
/// when the places are not followed.
pub(super) fn where_the_call_returns_to() -> Option<usize> {
    FOLLOWING.get().map(|following| (following.returns_to)())
}

extern "system" fn target_function<const INDEX: usize>(
    context: usize,
    second: usize,
    third: usize,
    fourth: usize,
    fifth: usize,
    sixth: usize,
    seventh: usize,
    eighth: usize,
) -> usize {
    // Read before anything of the game is called: an inner function's gate writes the same word.
    let returns_to = FOLLOWING.get().map(|following| (following.returns_to)());
    if let Some(returns_to) = returns_to {
        passes_of(context, |passes| passes.target_function_entered(returns_to));
    }
    let code = *TARGET_FUNCTION_CODE[INDEX]
        .get()
        .expect("the seam is routed here only after this was set");
    // SAFETY: the game's own function, kept by the seam, with the words the game passed; it
    // takes no more of them than these (written down above).
    let result = unsafe { std::mem::transmute::<usize, EightWords>(code)(context, second, third, fourth, fifth, sixth, seventh, eighth) };
    if returns_to.is_some() {
        passes_of(context, |passes| passes.target_function_left());
    }
    result
}

fn replacement_of_target_function(index: usize) -> Option<usize> {
    macro_rules! replacements {
        ($($index:literal),*) => { [$(target_function::<$index> as *const () as usize),*] };
    }
    let replacements: [usize; TARGET_FUNCTIONS.len()] = replacements!(0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13);
    replacements.get(index).copied()
}

/// Routes the seam of the function of `TARGET_FUNCTIONS` named `name`.
///
/// # Safety
/// `game` must be the running game's image with its code in place, and `seam` installed on
/// that function of it.
pub unsafe fn route_function(name: &str, game: &LocatedGame<'_>, seam: &Seam) -> Result<(), NotFollowed> {
    follow(game)?;
    let index = TARGET_FUNCTIONS
        .iter()
        .position(|function| *function == name)
        .ok_or(NotFollowed::NotAFunctionThatSetsTargets)?;
    let replacement = replacement_of_target_function(index).expect("one replacement for each function");
    TARGET_FUNCTION_CODE[index]
        .set(seam.original())
        .map_err(|_| NotFollowed::RoutedBefore)?;
    seam.route_to(replacement);
    Ok(())
}
