//! Who makes the textures of numbers of written planes of depth
//! (`super::written_depth_planes`): the layer's own library. Thin: the library makes, and a
//! texture let go waits until the lists recorded by then have run.
use super::given_back_after_lists::GivenBackAfterLists;
use super::written_depth_planes::{MakesTexturesOfNumbers, NumbersMade};
use crate::platform::start::started;
use graphics_layer_metal::render_pass::TextureHandle;
use graphics_layer_metal::target_texture::TargetTextureDescription;

pub struct TheLibraryMakesThem {
    let_go: GivenBackAfterLists,
}

/// The one maker of the running game.
pub static OF_THE_LIBRARY: TheLibraryMakesThem = TheLibraryMakesThem {
    let_go: GivenBackAfterLists::new(),
};

impl MakesTexturesOfNumbers for TheLibraryMakesThem {
    fn texture(&self, description: TargetTextureDescription) -> Option<NumbersMade> {
        self.let_go.give_back_what_has_run();
        let made = started()?.queue.library().texture_programs_write(&description)?;
        Some(NumbersMade {
            texture: made.texture,
            id_in_a_heap: made.resource_id,
        })
    }

    fn let_go_when_no_list_names_it(&self, texture: TextureHandle) {
        // SAFETY: the book of written planes lets a texture go after no slot of the heap of
        // views shows it and no dispatch can ask for it; the lists that name it are put.
        unsafe { self.let_go.let_go(texture.0) };
        self.let_go.give_back_what_has_run();
    }

    fn waiting_to_go(&self) -> u64 {
        self.let_go.waiting_count()
    }
}
