//! What the layer reads of a context for a clear it makes a pass of: the list the context
//! records into, and the facts of each target's texture (`crate::pass::clear_pass`).
use super::answering::LocatedGame;
use super::games_context::{NotOwn, place_of};
use super::pass_targets::TargetFactsReader;
use super::target_textures_of_the_layer::{texture_of_a_colour_target, texture_of_a_depth_target};
use crate::pass::clear_pass::{ClearOfATarget, ClearedPlanes, ClearedTexture};
use crate::pass::host::ListObject;
use crate::pass::render_run::TextureOfATarget;
use crate::resources::places::PlacesError;
use crate::resources::tracking::ClearValue;
use crate::sga::ContextKind;
use crate::translation::viewport_scissor::TargetExtent;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClearsNotRead {
    Context(NotOwn),
    Places(PlacesError),
}

pub(super) struct ClearsReader {
    facts: TargetFactsReader,
    list_in_context: usize,
}

impl ClearsReader {
    pub(super) fn new(kind: ContextKind, game: &LocatedGame<'_>) -> Result<Self, ClearsNotRead> {
        Ok(Self {
            facts: TargetFactsReader::new(game).map_err(ClearsNotRead::Places)?,
            list_in_context: place_of(kind, game, "list").map_err(ClearsNotRead::Context)?,
        })
    }

    /// The list `context` records into, if it has one open.
    ///
    /// # Safety
    /// A live context of the kind this was made for.
    pub(super) unsafe fn list_of(&self, context: usize) -> Option<ListObject> {
        // SAFETY: a word place inside the caller's live context.
        let list = unsafe { ((context + self.list_in_context) as *const usize).read_unaligned() };
        (list != 0).then_some(ListObject(list))
    }

    /// The texture of the target of `clear`, to be cleared to `value`.
    ///
    /// # Safety
    /// On the thread that records into the context the target is bound by, which is live.
    pub(super) unsafe fn texture_of(&self, clear: &ClearOfATarget, value: Option<ClearValue>) -> ClearedTexture {
        // SAFETY: the caller's.
        let facts = unsafe { self.facts.facts_of(&clear.target) };
        let attached = match clear.planes {
            // SAFETY: the caller's: the target is bound by a live context.
            ClearedPlanes::Colour => unsafe { texture_of_a_colour_target(&clear.target) },
            ClearedPlanes::Depth { .. } => texture_of_a_depth_target(&clear.target),
        };
        ClearedTexture {
            texture: TextureOfATarget {
                extent: TargetExtent {
                    width: facts.width,
                    height: facts.height,
                },
                mip_count: facts.mip_count,
                layer_count: facts.layer_count,
                attached,
            },
            has_stencil_plane: facts.has_stencil,
            sample_count: facts.sample_count,
            value,
        }
    }
}
