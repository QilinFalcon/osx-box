//! The device the lists of passes are encoded for, asked through the layer's own library: what
//! it can do, and the states it makes that a list names by a handle.
//!
//! Before the layer has started nothing is answered: no bounds are tested and no state is
//! made, so a draw that needs either is refused.
use graphics_layer_metal::depth_stencil::DepthStencilStatus;
use graphics_layer_metal::native_library::NativeLibrary;
use graphics_layer_metal::render_pass::{DepthStencilDescription, DepthStencilStateHandle};
use std::sync::OnceLock;

static LIBRARY: OnceLock<NativeLibrary> = OnceLock::new();

/// From now on the passes ask the device behind `library`. Said once, when the layer starts.
pub fn is_behind(library: NativeLibrary) {
    let _ = LIBRARY.set(library);
}

/// Whether the device has the depth bounds test, as it said itself when the library opened.
pub fn tests_depth_bounds() -> bool {
    LIBRARY.get().is_some_and(NativeLibrary::gpu_tests_depth_bounds)
}

pub fn depth_stencil_state(description: &DepthStencilDescription) -> Result<DepthStencilStateHandle, DepthStencilStatus> {
    LIBRARY
        .get()
        .ok_or(DepthStencilStatus::RefusedByTheDevice)?
        .depth_stencil_state(description)
}
