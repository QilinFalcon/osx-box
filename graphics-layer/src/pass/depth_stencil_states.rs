//! The depth-stencil states of the layer: every different description is made once, by the
//! layer's own device (`super::device`), and stands as long as the device. A draw names its state in the
//! list by the handle, so nothing looks one up when the list is checked or encoded.
use super::host::PassHost;
use graphics_layer_metal::depth_stencil::DepthStencilStatus;
use graphics_layer_metal::render_pass::{DepthStencilDescription, DepthStencilStateHandle};
use std::sync::RwLock;

type Made = Vec<(DepthStencilDescription, DepthStencilStateHandle)>;

/// Few by nature: the game's own table of prepared depth-stencil states is small, and a
/// description is one of them told for the planes of a depth target.
static MADE: RwLock<Made> = RwLock::new(Vec::new());

fn known(made: &Made, description: &DepthStencilDescription) -> Option<DepthStencilStateHandle> {
    made.iter().find(|(of, _)| of == description).map(|(_, handle)| *handle)
}

/// The state for `description`. A description the device makes none of is asked for again by
/// the next draw that has it, and that draw is refused as this one.
pub fn depth_stencil_state(
    host: &dyn PassHost,
    description: &DepthStencilDescription,
) -> Result<DepthStencilStateHandle, DepthStencilStatus> {
    if let Some(handle) = known(&MADE.read().unwrap_or_else(|poisoned| poisoned.into_inner()), description) {
        return Ok(handle);
    }
    let mut made = MADE.write().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(handle) = known(&made, description) {
        return Ok(handle);
    }
    let handle = host.make_depth_stencil_state(description)?;
    made.push((*description, handle));
    Ok(handle)
}

pub fn made_count() -> usize {
    MADE.read().unwrap_or_else(|poisoned| poisoned.into_inner()).len()
}

/// What a host of the tests gives for `description`: the same from every one of them, since
/// what was made is kept for the process.
#[cfg(test)]
pub fn made_up_handle_of(description: &DepthStencilDescription) -> DepthStencilStateHandle {
    let sum = description
        .words()
        .iter()
        .fold(1u64, |sum, word| sum.wrapping_mul(31).wrapping_add(*word));
    DepthStencilStateHandle(std::num::NonZeroU64::new(sum | 1 << 63).expect("a bit is set"))
}
