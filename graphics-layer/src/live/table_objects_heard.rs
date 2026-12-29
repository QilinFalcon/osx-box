//! Routes the seam of the function of the game that builds a table object
//! (`crate::resources::table_object`) whole from what a context has bound. The game's code
//! answers every call; after it the layer's heap of views (`super::heap_of_views`) is told,
//! as after a fill (`super::table_fills_heard`).
//!
//! The game writes single slots of a table object after its build as well (one read view,
//! or a view it makes of raw memory). It does that through the device's copy of records,
//! which the heap hears (`crate::platform::view_records`): no seam here.
use super::answering::LocatedGame;
use crate::resources::places::PlacesError;
use crate::resources::table_object::TableObjectPlaces;
use crate::takeover::Seam;
use std::sync::OnceLock;

pub const TABLE_OBJECT_BUILD: &str = "table_object_build";

/// The game's build of a table object: context, table object.
type BuildFunction = unsafe extern "system" fn(usize, usize);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotHeard {
    Places(PlacesError),
    RoutedBefore,
}

struct HeardBuild {
    object: TableObjectPlaces,
    the_games_code: BuildFunction,
}

static BUILD: OnceLock<HeardBuild> = OnceLock::new();

extern "system" fn table_object_build(context: usize, object: usize) {
    let heard = BUILD.get().expect("the seam is routed here only after this was set");
    // SAFETY: the address of the game's own function, kept by the seam, called with the
    // arguments the game passed for this call.
    unsafe { (heard.the_games_code)(context, object) };
    // SAFETY: the game called its build with this object, and discovery read the places
    // from this image.
    let table = unsafe { heard.object.read(object) };
    // SAFETY: right after the game's build wrote every record of the object's layout.
    unsafe { super::heap_of_views::a_table_was_built(table.layout, table.records) };
}

/// Routes the seam of the build of a table object to the code above.
///
/// # Safety
/// `game` must be the running game's image with its code in place, and `seam` the installed
/// seam of `table_object_build` in it.
pub unsafe fn route_build(game: &LocatedGame<'_>, seam: &Seam) -> Result<(), NotHeard> {
    let heard = HeardBuild {
        object: TableObjectPlaces::from_fields(|field| game.field(field)).map_err(NotHeard::Places)?,
        // SAFETY: the seam keeps the way into the game's own function, which has this signature.
        the_games_code: unsafe { std::mem::transmute::<usize, BuildFunction>(seam.original()) },
    };
    BUILD.set(heard).map_err(|_| NotHeard::RoutedBefore)?;
    seam.route_to(table_object_build as extern "system" fn(usize, usize) as *const () as usize);
    Ok(())
}
