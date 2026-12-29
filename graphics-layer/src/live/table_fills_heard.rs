//! Routes the seam of a kind's table fill: the game's code fills the table from what the
//! context has bound, and after it the layer's heap of views (`super::heap_of_views`) is told
//! what was filled where.
use super::answering::LocatedGame;
use crate::reading::tables::{PlacesError, TablePlaces};
use crate::sga::ContextKind;
use crate::takeover::Seam;
use std::sync::OnceLock;

pub const TABLE_FILL: &str = "table_fill";

/// The game's table fill: context, table layout, where the table's records go.
type TableFillFunction = unsafe extern "system" fn(usize, usize, usize);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotHeard {
    Places(PlacesError),
    RoutedBefore,
}

struct HeardTableFill {
    places: TablePlaces,
    the_games_code: TableFillFunction,
}

static GRAPHICS_TABLE_FILL: OnceLock<HeardTableFill> = OnceLock::new();
static ASYNC_TABLE_FILL: OnceLock<HeardTableFill> = OnceLock::new();

fn heard_table_fill(kind: ContextKind) -> &'static OnceLock<HeardTableFill> {
    match kind {
        ContextKind::Graphics => &GRAPHICS_TABLE_FILL,
        ContextKind::Async => &ASYNC_TABLE_FILL,
    }
}

fn a_table_is_filled(kind: ContextKind, context: usize, layout: usize, table: usize) {
    let heard = heard_table_fill(kind)
        .get()
        .expect("the seam is routed here only after this was set");
    // SAFETY: the address of the game's own function, kept by the seam, called with the
    // arguments the game passed for this call.
    unsafe { (heard.the_games_code)(context, layout, table) };
    // SAFETY: on the thread that records into the context, right after the game's fill.
    unsafe { super::heap_of_views::a_table_was_filled(&heard.places, context, layout, table) };
}

extern "system" fn graphics_table_fill(context: usize, layout: usize, table: usize) {
    a_table_is_filled(ContextKind::Graphics, context, layout, table);
}

extern "system" fn async_table_fill(context: usize, layout: usize, table: usize) {
    a_table_is_filled(ContextKind::Async, context, layout, table);
}

/// Routes the seam of one kind's table fill to the code above.
///
/// # Safety
/// `game` must be the running game's image with its code in place, and `seam` the installed
/// seam of this kind's table fill in it.
pub unsafe fn route_table_fill(kind: ContextKind, game: &LocatedGame<'_>, seam: &Seam) -> Result<(), NotHeard> {
    let heard = HeardTableFill {
        places: TablePlaces::from_fields(game.base, |field| game.field(&kind.name_of_its_own(field))).map_err(NotHeard::Places)?,
        // SAFETY: the seam keeps the way into the game's own function, which has this signature.
        the_games_code: unsafe { std::mem::transmute::<usize, TableFillFunction>(seam.original()) },
    };
    heard_table_fill(kind).set(heard).map_err(|_| NotHeard::RoutedBefore)?;
    let replacement: extern "system" fn(usize, usize, usize) = match kind {
        ContextKind::Graphics => graphics_table_fill,
        ContextKind::Async => async_table_fill,
    };
    seam.route_to(replacement as *const () as usize);
    Ok(())
}
