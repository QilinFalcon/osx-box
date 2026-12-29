//! The library as the maker of whole textures programs write (`native/library_streamed_textures.h`,
//! entry 56): the textures that stand for a plane of a depth texture while programs write it.
//!
//! The texture is resident from its making and is held once for whoever asked, who gives it
//! back through the library's `give_back` when no list that names it can still run.
use super::{Entry, NativeLibrary};
use crate::render_pass::TextureHandle;
use crate::target_texture::{TARGET_TEXTURE_WORD_COUNT, TargetTextureDescription};

#[repr(C)]
struct Words {
    description: [u64; TARGET_TEXTURE_WORD_COUNT],
    texture: u64,
    resource_id: u64,
    status: u64,
}

/// A texture made, and the id an entry of a heap of views names it by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextureProgramsWrite {
    pub texture: TextureHandle,
    pub resource_id: u64,
}

impl NativeLibrary {
    /// Nothing where the native side makes no texture of the description or the device gave
    /// none; never a texture with the id 0.
    pub fn texture_programs_write(&self, description: &TargetTextureDescription) -> Option<TextureProgramsWrite> {
        let mut words = Words {
            description: description.words(),
            texture: 0,
            resource_id: 0,
            status: 0,
        };
        self.enter(Entry::TextureProgramsWrite, &mut words);
        (words.texture != 0 && words.resource_id != 0).then_some(TextureProgramsWrite {
            texture: TextureHandle(words.texture),
            resource_id: words.resource_id,
        })
    }
}
