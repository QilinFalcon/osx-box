//! A view of a texture, in Metal's terms: what `newTextureViewWithPixelFormat:textureType:
//! levels:slices:` of a texture is asked for. Only the description; nothing here makes one yet.
//!
//! The components stand as the format has them: a view described here has no swizzle.
use crate::pixel_format::ColourPixelFormat;

/// The type of texture a view is (`MTLTextureType`), of those the layer describes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u64)]
pub enum ViewTextureType {
    /// `MTLTextureType2D`.
    Flat = 2,
    /// `MTLTextureType2DArray`.
    FlatArray = 3,
    /// `MTLTextureType3D`: rows, columns and depth; no layers.
    Volume = 7,
    /// `MTLTextureTypeCube`: six slices of a flat texture in layers, seen as a cube.
    Cube = 5,
    /// `MTLTextureTypeCubeArray`: sixes of slices of a flat texture in layers.
    CubeArray = 6,
}

impl ViewTextureType {
    /// The number Metal gives this type.
    pub const fn metal_number(self) -> u64 {
        self as u64
    }
}

/// One level of some slices of a texture, as a colour target.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ColourTargetView {
    pub pixel_format: ColourPixelFormat,
    pub texture_type: ViewTextureType,
    /// The level of the texture the view shows; the view itself has one level.
    pub level: u32,
    pub first_slice: u32,
    pub slice_count: u32,
}
