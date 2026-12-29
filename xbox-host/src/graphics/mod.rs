//! The console's graphics modules, as far as they are not the layer's own.
pub mod texture_layout;
pub mod upscaler;

#[cfg(windows)]
pub mod edge;
#[cfg(windows)]
mod texture_computer;
