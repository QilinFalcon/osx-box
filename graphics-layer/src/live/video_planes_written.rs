//! The bytes of a video's planes, changed by the decoder: heard at the game's function that
//! flushes them from the CPU's cache after each frame. The decoder writes into the memory of
//! textures without a lock and without a copy, so this call is the game's only word that
//! those bytes changed; the layer's textures of the planes get their levels brought again
//! (`streamed_textures_of_the_layer::the_cpu_may_have_written`). No memory is watched.
//!
//! The game's own function runs first, with what the game passed.
//!
//! Read in the code of the one build; nothing of it ran.
//!
//! WHAT GOES WHEN: the rows go with the reports of the layer. The seam stays.
use super::answering::LocatedGame;
use super::streamed_textures_of_the_layer;
use crate::report::StageReport;
use crate::resources::video_planes::{VideoPlanesPlaces, textures_decoded_into};
use crate::takeover::Seam;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

pub const VIDEO_PLANES_FLUSH: &str = "video_planes_flush";

type FourWordFunction = unsafe extern "system" fn(usize, usize, usize, usize) -> usize;

struct Hearing {
    places: VideoPlanesPlaces,
    the_games_flush: FourWordFunction,
    frames: AtomicU64,
    planes_brought_again: AtomicU64,
    planes_that_are_nobodys: AtomicU64,
}

static HEARING: OnceLock<Hearing> = OnceLock::new();

extern "system" fn planes_flushed(player: usize, second: usize, third: usize, fourth: usize) -> usize {
    let hearing = HEARING.get().expect("the seam is routed here only after this was set");
    // SAFETY: the game's own code with the game's own words.
    let result = unsafe { (hearing.the_games_flush)(player, second, third, fourth) };
    // SAFETY: the player the game passed its function, which has just read the same of it.
    let planes = unsafe { textures_decoded_into(&hearing.places, player) };
    let mut written = planes.into_iter().flatten().peekable();
    if written.peek().is_some() {
        hearing.frames.fetch_add(1, Ordering::Relaxed);
    }
    for texture in written {
        let count = match streamed_textures_of_the_layer::the_cpu_may_have_written(texture) {
            true => &hearing.planes_brought_again,
            false => &hearing.planes_that_are_nobodys,
        };
        count.fetch_add(1, Ordering::Relaxed);
    }
    result
}

/// Hears the function from now on.
///
/// # Safety
/// `game` must be the running game's image with its code in place, and `seam` the installed
/// seam of `VIDEO_PLANES_FLUSH` in it.
pub unsafe fn route(game: &LocatedGame<'_>, seam: &Seam) -> Result<(), String> {
    if game.discovery.is_look_alike(VIDEO_PLANES_FLUSH) {
        return Err(format!("{VIDEO_PLANES_FLUSH} is one of several functions of the same shape"));
    }
    game.code_address(VIDEO_PLANES_FLUSH)
        .map_err(|_| format!("{VIDEO_PLANES_FLUSH} is not located"))?;
    let places = VideoPlanesPlaces::from_fields(|field| game.field(field)).map_err(|error| format!("{error:?}"))?;
    let hearing = Hearing {
        places,
        // SAFETY: the seam keeps the way into the game's own function, which takes the player
        // in its first register (read in the one build).
        the_games_flush: unsafe { std::mem::transmute::<usize, FourWordFunction>(seam.original()) },
        frames: AtomicU64::new(0),
        planes_brought_again: AtomicU64::new(0),
        planes_that_are_nobodys: AtomicU64::new(0),
    };
    HEARING.set(hearing).map_err(|_| "routed before".to_string())?;
    seam.route_to(planes_flushed as *const () as usize);
    Ok(())
}

pub fn report() -> Option<StageReport> {
    let hearing = HEARING.get()?;
    let count = |count: &AtomicU64| count.load(Ordering::Relaxed);
    Some(StageReport {
        name: "video_planes_written".to_string(),
        counts: vec![
            ("frames of a video decoded into textures", count(&hearing.frames)),
            (
                "planes of the layer's, their levels brought again",
                count(&hearing.planes_brought_again),
            ),
            (
                "PLANES THAT ARE NOBODY'S: the frame's bytes are not taken",
                count(&hearing.planes_that_are_nobodys),
            ),
        ],
        first_difference: None,
    })
}
