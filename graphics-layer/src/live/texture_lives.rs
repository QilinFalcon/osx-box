//! The two ends of the life of a texture of the game: its seams on the function that makes
//! a texture (`TEXTURE_CREATE`) and on the one that gives it back (`TEXTURE_RELEASE`). The
//! game's functions run with what the game passed; whoever in the layer keeps something for a
//! texture is told of both.
use super::answering::LocatedGame;
use crate::pass::bound::ResourceObject;
use crate::takeover::Seam;
use std::sync::OnceLock;

/// The seam of the game's function that makes a texture.
pub const TEXTURE_CREATE: &str = "texture_create";
/// The seam of the game's function that gives a texture back.
pub const TEXTURE_RELEASE: &str = "texture_release";

type FourWordFunction = unsafe extern "system" fn(usize, usize, usize, usize) -> usize;

static GAMES_CREATE: OnceLock<FourWordFunction> = OnceLock::new();
static GAMES_RELEASE: OnceLock<FourWordFunction> = OnceLock::new();

/// WRITTEN DOWN, NOT DERIVED: the function that makes a texture says in the low byte of
/// what it gives back whether it made it.
fn was_made(given_back: usize) -> bool {
    given_back.to_le_bytes()[0] != 0
}

extern "system" fn texture_create(texture: usize, given: usize, third: usize, fourth: usize) -> usize {
    let the_games_code = GAMES_CREATE.get().expect("the seam is routed here only after this was set");
    // SAFETY: the game's own function, kept by the seam, with what the game passed.
    let given_back = unsafe { the_games_code(texture, given, third, fourth) };
    if was_made(given_back) {
        let texture = ResourceObject(texture);
        // SAFETY (all): the game has just made this texture on this thread; what it was given
        // with it is the caller's and alive. The first is first, so that those below can say
        // what stands for it.
        unsafe {
            super::textures_of_the_game::TEXTURES.a_texture_was_made(texture);
            super::target_textures_of_the_layer::a_texture_was_made(texture, given);
            super::streamed_textures_of_the_layer::a_texture_was_made(texture, given);
        }
    }
    given_back
}

extern "system" fn texture_release(texture: usize, second: usize, third: usize, fourth: usize) -> usize {
    super::target_textures_of_the_layer::a_texture_is_given_back(ResourceObject(texture));
    super::streamed_texture_calls::a_texture_is_given_back(ResourceObject(texture));
    super::streamed_textures_of_the_layer::a_texture_is_given_back(ResourceObject(texture));
    super::written_depth_planes::a_texture_is_given_back(ResourceObject(texture));
    super::textures_the_cpu_reads::a_texture_is_given_back(ResourceObject(texture));
    super::rows_read_back::a_texture_is_given_back(ResourceObject(texture));
    super::textures_of_the_game::TEXTURES.a_texture_is_given_back(ResourceObject(texture));
    let the_games_code = GAMES_RELEASE.get().expect("the seam is routed here only after this was set");
    // SAFETY: the game's own function, kept by the seam, with what the game passed.
    unsafe { the_games_code(texture, second, third, fourth) }
}

/// Routes the seam of the game's function that gives a texture back. The function is known
/// by its shape alone, so it is routed only where exactly one function of the image has it.
///
/// # Safety
/// `game` must be the running game's image with its code in place, and `seam` the installed
/// seam of `TEXTURE_RELEASE` in it.
pub unsafe fn route_texture_release(game: &LocatedGame<'_>, seam: &Seam) -> Result<(), String> {
    if game.discovery.is_look_alike(TEXTURE_RELEASE) {
        return Err(format!("{TEXTURE_RELEASE} is one of several functions of the same shape"));
    }
    // SAFETY: the seam keeps the way into the game's own function, which takes its one
    // word, the texture, in a register (read in the one build).
    let the_games_code = unsafe { std::mem::transmute::<usize, FourWordFunction>(seam.original()) };
    GAMES_RELEASE.set(the_games_code).map_err(|_| "routed before".to_string())?;
    seam.route_to(texture_release as extern "system" fn(usize, usize, usize, usize) -> usize as *const () as usize);
    Ok(())
}

/// Routes the seam of the game's function that makes a texture.
///
/// # Safety
/// `seam` must be the installed seam of `TEXTURE_CREATE` in the running game's image, its
/// code in place.
pub unsafe fn route_texture_create(seam: &Seam) -> Result<(), String> {
    // SAFETY: the seam keeps the way into the game's own function, which takes the texture and
    // what is given for it in registers.
    let the_games_code = unsafe { std::mem::transmute::<usize, FourWordFunction>(seam.original()) };
    GAMES_CREATE.set(the_games_code).map_err(|_| "routed before".to_string())?;
    seam.route_to(texture_create as extern "system" fn(usize, usize, usize, usize) -> usize as *const () as usize);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::was_made;

    #[test]
    fn only_the_low_byte_of_what_the_function_gives_back_says_whether_a_texture_was_made() {
        assert!(was_made(1));
        assert!(was_made(0xffff_ff01));
        assert!(!was_made(0));
        assert!(!was_made(0xffff_ff00));
    }
}
