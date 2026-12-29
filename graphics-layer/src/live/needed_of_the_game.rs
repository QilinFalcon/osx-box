//! What the layer needs of the game's image before it can start, said in one place so that
//! the entry (`super::windows_entry`), the start (`super::start_up`) and a test on the game's
//! file ask the same: the names of every seam, where each goes and whether a seam can be put
//! there, and the places the start reads.
//!
//! What the seams and the parts read when they are routed and turned on is asked by routing
//! them (`super::routing::turn_on_and_route`), which needs no running game either.
use super::answering::LocatedGame;
use super::plan::{NoSeam, PlannedPlace, plan_seams};
use crate::discovery::Discovery;
use crate::image::Image;
use crate::rays::memory_calls::{self, PlacesOfTheEnded};
use crate::resources::places::PlacesError;
use crate::shape::certain_extent_of_function;
use crate::takeover::{SeamPlace, TakeoverError, moved_for_a_function_seam, word_can_be_replaced};

/// The seams of the game's own functions the start routes.
pub const GRAPHICS_LAYER_OF_THE_START: [&str; 3] = [memory_calls::SET_ASIDE, memory_calls::GIVE_BACK, memory_calls::END];

/// The name of every seam the layer installs: those it routes and those of the start.
pub fn names_of_every_seam() -> Vec<String> {
    super::routing::names_of_the_seams()
        .chain(GRAPHICS_LAYER_OF_THE_START.iter().map(|name| name.to_string()))
        .collect()
}

/// Why a seam the layer needs cannot be installed in this image.
#[derive(Debug, PartialEq, Eq)]
pub enum WhyNoSeam {
    /// Discovery gives it no place.
    NoPlace(NoSeam),
    TheLengthOfItsFunctionIsNotCertain,
    TheBytesOfItsFunctionAreNotInTheImage,
    /// What the take-over refuses of the place before it writes anything.
    Refused(TakeoverError),
}

#[derive(Debug, PartialEq, Eq)]
pub struct SeamCannotBeInstalled {
    pub name: String,
    pub why: WhyNoSeam,
}

fn place_of(image: &Image<'_>, place: PlannedPlace) -> Result<SeamPlace, WhyNoSeam> {
    match place {
        PlannedPlace::TableEntry { entry } => {
            let entry_address = image.address_of(entry) as usize;
            word_can_be_replaced(entry_address).map_err(WhyNoSeam::Refused)?;
            Ok(SeamPlace::TableEntry { entry_address })
        }
        PlannedPlace::FunctionEntry { code } => {
            let extent = certain_extent_of_function(image, code).ok_or(WhyNoSeam::TheLengthOfItsFunctionIsNotCertain)?;
            let function_byte_count = (extent.end - extent.start) as usize;
            let function = image
                .read(code, function_byte_count)
                .ok_or(WhyNoSeam::TheBytesOfItsFunctionAreNotInTheImage)?;
            let code_address = image.address_of(code) as usize;
            moved_for_a_function_seam(function, code_address).map_err(WhyNoSeam::Refused)?;
            Ok(SeamPlace::FunctionEntry {
                code_address,
                function_byte_count,
            })
        }
    }
}

/// Where every seam of `names_of_every_seam` goes in `image`, in that order, or the first
/// that cannot be installed: no place, a function of no certain length, or a place the
/// take-over refuses. Nothing is written. What is left to fail at the installing is what
/// the running process decides: memory near the image, and its protection.
pub fn places_of_every_seam(image: &Image<'_>, discovery: &Discovery) -> Result<Vec<(String, SeamPlace)>, SeamCannotBeInstalled> {
    let names = names_of_every_seam();
    let plan = plan_seams(discovery, names.iter().map(String::as_str)).map_err(|not_planned| SeamCannotBeInstalled {
        name: not_planned.name,
        why: WhyNoSeam::NoPlace(not_planned.why),
    })?;
    let placed = plan.into_iter().map(|seam| match place_of(image, seam.place) {
        Ok(place) => Ok((seam.name, place)),
        Err(why) => Err(SeamCannotBeInstalled { name: seam.name, why }),
    });
    placed.collect()
}

/// A part the start turns on whose places discovery has not all found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacesOfTheStartMissing {
    pub part: &'static str,
    pub why: PlacesError,
}

pub fn ended_structures(game: &LocatedGame<'_>) -> Result<PlacesOfTheEnded, PlacesError> {
    PlacesOfTheEnded::of(|name| game.field(name))
}

/// Whether discovery has every place the start reads of the game. Asked first, so that an
/// image the layer cannot read starts nothing of the layer's own.
pub fn places_of_the_start_stand(game: &LocatedGame<'_>) -> Result<(), PlacesOfTheStartMissing> {
    let missing = |part| move |why| PlacesOfTheStartMissing { part, why };
    ended_structures(game).map_err(missing("ray structures of the layer"))?;
    super::streamed_textures_of_the_layer::places_stand(game).map_err(missing(super::streamed_textures_of_the_layer::NAME))?;
    super::target_textures_of_the_layer::places_stand(game).map_err(missing(super::target_textures_of_the_layer::NAME))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_seams_of_the_start_are_functions_sga_declares_and_none_is_routed_as_well() {
        let routed: Vec<String> = super::super::routing::names_of_the_seams().collect();
        for name in GRAPHICS_LAYER_OF_THE_START {
            assert!(
                crate::sga::direct_functions::DIRECT_FUNCTIONS
                    .iter()
                    .any(|function| function.name == name),
                "{name}"
            );
            assert!(!routed.iter().any(|routed| routed == name), "{name}");
        }
        assert_eq!(names_of_every_seam().len(), routed.len() + GRAPHICS_LAYER_OF_THE_START.len());
    }
}
