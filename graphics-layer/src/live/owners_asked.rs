//! What the owners of textures say of a view the device has just made, in words: for the
//! frame book's rows of the views marked "a texture none of the layer's owners has"
//! (`crate::frame_book::marked`), which are to tell whose such a view should have been and
//! why it is not. Only asks; changes and counts nothing.
//!
//! - A view on a resource: which texture of the game's has the resource and what an owner
//!   said for it (`textures_of_the_game`), why the textures the GPU writes made none for it,
//!   and what their views said of this view.
//! - Any view: whether it was made inside the game's building of a view, and what the
//!   streamed textures said of that view (`streamed_texture_calls`). A view of memory at an
//!   address names no resource, so this is all that is known of whose it is.
use super::views_of_target_textures::CameOfAView;
use super::{streamed_texture_calls, target_textures_of_the_layer, textures_of_the_game::TEXTURES, views_of_target_textures};

fn of_the_building(said_of_the_view_being_built: Option<&str>) -> String {
    match said_of_the_view_being_built {
        Some(said) => format!("made inside the game's building of a view, of which the streamed textures said: {said}"),
        None => "made outside the game's building of a view".to_string(),
    }
}

fn in_words(of_the_object: &str, why_not_made: Option<&str>, came: &str, said_of_the_view_being_built: Option<&str>) -> String {
    let not_made = why_not_made.map_or(String::new(), |why| format!("; the textures the GPU writes made none: {why}"));
    format!(
        "{of_the_object}{not_made}; {}: {came}; {}",
        views_of_target_textures::OWNER,
        of_the_building(said_of_the_view_being_built)
    )
}

/// Of a view the device has just made on the resource `object` (0: on none), of which the
/// views of the textures the GPU writes said `came`. On the thread of the device's call.
pub fn of_a_view_on_a_resource(object: usize, came: CameOfAView) -> String {
    let (texture, of_the_object) = TEXTURES.said_of_the_object(object);
    let why_not_made = texture.and_then(target_textures_of_the_layer::why_not_made);
    in_words(
        &of_the_object,
        why_not_made,
        &came.in_words(),
        streamed_texture_calls::said_of_the_view_being_built(),
    )
}

/// Of a view the device has just made of memory at an address, of which the views of the
/// textures the GPU writes said `came` where it is a view of a texture. On the thread of
/// the device's call.
pub fn of_a_view_at_an_address(came: Option<CameOfAView>) -> String {
    let of_the_building = of_the_building(streamed_texture_calls::said_of_the_view_being_built());
    match came {
        Some(came) => format!("{}: {}; {of_the_building}", views_of_target_textures::OWNER, came.in_words()),
        None => of_the_building,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_owner_asked_has_its_word_in_the_order_they_are_asked() {
        assert_eq!(
            in_words(
                "no owner said a texture for the game's texture on the resource",
                Some("not of a kind the layer makes: neither a target nor written by programs"),
                "on no texture of theirs",
                Some("view built: not the view the texture keeps, of a texture the layer has none for"),
            ),
            "no owner said a texture for the game's texture on the resource; the textures the GPU writes made none: not of a kind the \
             layer makes: neither a target nor written by programs; the views of the textures the GPU writes: on no texture of theirs; \
             made inside the game's building of a view, of which the streamed textures said: view built: not the view the texture \
             keeps, of a texture the layer has none for"
        );
    }

    #[test]
    fn a_view_made_outside_the_building_of_a_view_says_so() {
        assert_eq!(of_the_building(None), "made outside the game's building of a view");
        assert_eq!(
            in_words("no texture the game made has the resource", None, "on no texture of theirs", None),
            "no texture the game made has the resource; the views of the textures the GPU writes: on no texture of theirs; made outside \
             the game's building of a view"
        );
    }
}
