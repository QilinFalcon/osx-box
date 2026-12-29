//! The game's image in this process with what discovery found in it (`LocatedGame`): what
//! every piece of the layer that routes a seam reads its places and the game's own functions
//! from.
use crate::discovery::Discovery;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotRouted {
    /// A piece of the game's code that is needed was not located.
    CodeNotLocated {
        name: String,
    },
    FieldNotKnown {
        name: String,
    },
}

/// The game's image in this process, with what discovery found in it.
pub struct LocatedGame<'discovery> {
    pub base: usize,
    pub discovery: &'discovery Discovery,
}

impl LocatedGame<'_> {
    pub(super) fn field(&self, name: &str) -> Option<i64> {
        self.discovery.fields.get(name)?.as_ref().ok().copied()
    }

    pub(super) fn code_address(&self, name: &str) -> Result<usize, NotRouted> {
        let located = self.discovery.functions.get(name).and_then(|location| location.as_ref().ok());
        let code = located.ok_or_else(|| NotRouted::CodeNotLocated { name: name.to_string() })?;
        Ok(self.base + *code as usize)
    }
}
