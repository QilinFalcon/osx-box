//! The entries of the layer's native library for the textures the GPU writes
//! (`native/library_target_textures.h`): a whole texture from its description, and a view of
//! some levels and slices of it in a format of the view's own. Each makes one object and
//! decides nothing; whoever asks holds the handle and gives it back.
use crate::library_memory::MadeTexture;
use crate::native_library::{Entry, NativeLibrary};
use crate::pixel_format::TargetPixelFormat;
use crate::render_pass::TextureHandle;
use crate::target_texture::{TARGET_TEXTURE_WORD_COUNT, TargetTextureDescription};
use crate::texture_view::ViewTextureType;

/// Why there is no texture (`SeamsTargetTextureStatus`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NoTargetTexture {
    OfATypeNotMade = 1,
    /// No texel, or more mips than the extent has.
    OfAnExtentNotMade = 2,
    OfAUsageOrStorageNotMade = 3,
    RefusedByTheDevice = 4,
    /// A word the library does not have, or a texture without an id.
    NotAnswered = 5,
    /// Samples that are not 1, 2, 4 or 8 or that the device does not have; more than one
    /// with several mips or written by programs.
    OfSamplesNotMade = 6,
    /// Rows in a buffer that Metal has no texture over: of another shape, outside the buffer
    /// or not where a row can begin.
    OfRowsNotMade = 7,
}

impl NoTargetTexture {
    pub const ALL: [Self; 7] = [
        Self::OfATypeNotMade,
        Self::OfAnExtentNotMade,
        Self::OfAUsageOrStorageNotMade,
        Self::RefusedByTheDevice,
        Self::NotAnswered,
        Self::OfSamplesNotMade,
        Self::OfRowsNotMade,
    ];

    pub fn of_word(word: u64) -> Self {
        Self::ALL.into_iter().find(|status| *status as u64 == word).unwrap_or(Self::NotAnswered)
    }
}

/// Why there is no view (`SeamsLibraryTargetViewStatus`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NoViewOfATargetTexture {
    /// No texture, or levels or slices the texture does not have.
    OutsideItsTexture = 1,
    OfATypeNotMade = 2,
    /// Another format than the texture's, of a texture not made to be seen in one.
    OfATextureSeenInItsFormatOnly = 3,
    RefusedByTheDevice = 4,
    /// A word the library does not have, or a view without an id.
    NotAnswered = 5,
}

impl NoViewOfATargetTexture {
    pub const ALL: [Self; 5] = [
        Self::OutsideItsTexture,
        Self::OfATypeNotMade,
        Self::OfATextureSeenInItsFormatOnly,
        Self::RefusedByTheDevice,
        Self::NotAnswered,
    ];

    pub fn of_word(word: u64) -> Self {
        Self::ALL.into_iter().find(|status| *status as u64 == word).unwrap_or(Self::NotAnswered)
    }
}

/// Some levels and slices of a texture the GPU writes, in a format of the view's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ViewOfATargetTexture {
    pub pixel_format: TargetPixelFormat,
    pub texture_type: ViewTextureType,
    pub first_level: u32,
    pub level_count: u32,
    pub first_slice: u32,
    pub slice_count: u32,
}

/// Who makes the textures the GPU writes. Whoever asks holds what is made and lets it go: a
/// view before its texture, each once, and when no list that names it can still run.
pub trait TargetTextureMaker {
    /// The texture of `description`, resident from its making, with nothing defined in it.
    fn texture(&self, description: &TargetTextureDescription) -> Result<MadeTexture, NoTargetTexture>;

    /// # Safety
    /// `of` is a texture this maker made and that was not let go.
    unsafe fn view(&self, of: TextureHandle, view: &ViewOfATargetTexture) -> Result<MadeTexture, NoViewOfATargetTexture>;

    /// # Safety
    /// `view` is a view this maker made, let go here once; no list recorded later names it,
    /// and every list that names it has run.
    unsafe fn let_a_view_go(&self, view: TextureHandle);

    /// # Safety
    /// As `let_a_view_go`, for a texture; its views were let go before.
    unsafe fn let_a_texture_go(&self, texture: TextureHandle);
}

#[repr(C)]
#[derive(Default)]
struct TargetTextureWords {
    words: [u64; TARGET_TEXTURE_WORD_COUNT],
    status: u64,
    texture: u64,
    resource_id: u64,
}

#[repr(C)]
#[derive(Default)]
struct ViewWords {
    texture: u64,
    pixel_format: u64,
    texture_type: u64,
    first_level: u64,
    level_count: u64,
    first_slice: u64,
    slice_count: u64,
    first_component_as_the_second: u64,
    status: u64,
    view: u64,
    resource_id: u64,
}

impl TargetTextureMaker for NativeLibrary {
    fn texture(&self, description: &TargetTextureDescription) -> Result<MadeTexture, NoTargetTexture> {
        let mut words = TargetTextureWords { words: description.words(), ..Default::default() };
        self.enter(Entry::TargetTexture, &mut words);
        if words.status != 0 || words.texture == 0 || words.resource_id == 0 {
            return Err(NoTargetTexture::of_word(words.status));
        }
        Ok(MadeTexture { texture: TextureHandle(words.texture), resource_id: words.resource_id })
    }

    unsafe fn view(&self, of: TextureHandle, view: &ViewOfATargetTexture) -> Result<MadeTexture, NoViewOfATargetTexture> {
        let mut words = ViewWords {
            texture: of.0,
            pixel_format: view.pixel_format.metal_number(),
            texture_type: view.texture_type.metal_number(),
            first_level: view.first_level.into(),
            level_count: view.level_count.into(),
            first_slice: view.first_slice.into(),
            slice_count: view.slice_count.into(),
            first_component_as_the_second: view.pixel_format.the_first_component_is_read_as_the_second().into(),
            ..Default::default()
        };
        self.enter(Entry::ViewOfATargetTexture, &mut words);
        if words.status != 0 || words.view == 0 || words.resource_id == 0 {
            return Err(NoViewOfATargetTexture::of_word(words.status));
        }
        Ok(MadeTexture { texture: TextureHandle(words.view), resource_id: words.resource_id })
    }

    unsafe fn let_a_view_go(&self, view: TextureHandle) {
        self.enter(Entry::LetAViewGo, &mut { view.0 });
    }

    unsafe fn let_a_texture_go(&self, texture: TextureHandle) {
        // SAFETY: the caller's promise is this call's.
        unsafe { self.give_back(texture.0) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_sides_have_the_same_numbers() {
        let entries = include_str!("../native/library_target_textures.h");
        let textures = include_str!("../native/metal4_target_textures.h");
        for (header, name, number) in [
            (entries, "GRAPHICS_LAYER_LIBRARY_TARGET_TEXTURE", Entry::TargetTexture as u64),
            (entries, "GRAPHICS_LAYER_LIBRARY_VIEW_OF_A_TARGET_TEXTURE", Entry::ViewOfATargetTexture as u64),
            (entries, "GRAPHICS_LAYER_LIBRARY_TARGET_TEXTURE_WORD_COUNT", TARGET_TEXTURE_WORD_COUNT as u64),
            (textures, "SeamsTargetTextureMade", 0),
            (textures, "SeamsTargetTextureOfATypeNotMade", NoTargetTexture::OfATypeNotMade as u64),
            (textures, "SeamsTargetTextureOfAnExtentNotMade", NoTargetTexture::OfAnExtentNotMade as u64),
            (textures, "SeamsTargetTextureOfAUsageOrStorageNotMade", NoTargetTexture::OfAUsageOrStorageNotMade as u64),
            (textures, "SeamsTargetTextureRefusedByTheDevice", NoTargetTexture::RefusedByTheDevice as u64),
            (textures, "SeamsTargetTextureOfSamplesNotMade", NoTargetTexture::OfSamplesNotMade as u64),
            (textures, "SeamsTargetTextureOfRowsNotMade", NoTargetTexture::OfRowsNotMade as u64),
            (entries, "SeamsLibraryTargetViewMade", 0),
            (entries, "SeamsLibraryTargetViewOutsideItsTexture", NoViewOfATargetTexture::OutsideItsTexture as u64),
            (entries, "SeamsLibraryTargetViewOfATypeNotMade", NoViewOfATargetTexture::OfATypeNotMade as u64),
            (
                entries,
                "SeamsLibraryTargetViewOfATextureSeenInItsFormatOnly",
                NoViewOfATargetTexture::OfATextureSeenInItsFormatOnly as u64,
            ),
            (entries, "SeamsLibraryTargetViewRefusedByTheDevice", NoViewOfATargetTexture::RefusedByTheDevice as u64),
        ] {
            let line = format!("{name} = {number}");
            assert!(header.contains(&line), "{line}");
        }
    }

    #[test]
    fn a_word_the_library_does_not_have_is_no_answer() {
        assert_eq!(NoTargetTexture::of_word(2), NoTargetTexture::OfAnExtentNotMade);
        assert_eq!(NoTargetTexture::of_word(0), NoTargetTexture::NotAnswered);
        assert_eq!(NoViewOfATargetTexture::of_word(3), NoViewOfATargetTexture::OfATextureSeenInItsFormatOnly);
        assert_eq!(NoViewOfATargetTexture::of_word(9), NoViewOfATargetTexture::NotAnswered);
    }
}
