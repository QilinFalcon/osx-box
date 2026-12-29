//! Finds the described pieces of sga in an image, and refuses whatever it cannot find for sure.
//!
//! Three steps, each checking itself:
//! 1. method tables: the run of code pointers in read-only data whose methods line up with an
//!    interface of the description (`tables`);
//! 2. direct functions: the one function with the described shape that also has the described
//!    callers and callees (`functions`);
//! 3. field offsets: read from the operands of the code found, where all witnesses agree (`fields`).
//!
//! Anything not located carries the reason, and the caller leaves that piece to the game.

mod alignment;
mod fields;
mod functions;
mod tables;

use crate::description::Description;
use crate::image::{Image, Rva};
use crate::shape::ShapeReader;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotLocated {
    /// Nothing in the image has the described shape.
    NoCandidate,
    /// Several places fit and nothing tells them apart.
    Ambiguous {
        candidate_count: usize,
    },
    /// A table lines up with too few of the interface's methods.
    TooFewMethodsAligned {
        aligned_count: usize,
        method_count: usize,
    },
    /// The method's place in the table holds other code than described.
    CodeDiffers,
    /// The method lines up, but none of its neighbours does, so its place is not sure.
    NoAlignedNeighbour,
    /// The interface this method belongs to was not located.
    InterfaceNotLocated,
    /// Two interfaces claim the same table entry.
    ClaimedTwice,
    /// The code a field is read from was not located.
    WitnessCodeNotLocated,
    /// The instruction named by a witness has no such operand.
    WitnessOperandMissing,
    WitnessesDisagree,
    NoWitness,
}

pub type Located<Value> = Result<Value, NotLocated>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MethodLocation {
    /// Where the table stores the pointer to the method.
    pub table_entry: Rva,
    /// The method's code.
    pub code: Rva,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocatedMethod {
    pub name: String,
    pub location: Located<MethodLocation>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocatedInterface {
    pub name: String,
    /// In the order of the description.
    pub methods: Vec<LocatedMethod>,
}

impl LocatedInterface {
    pub fn method(&self, name: &str) -> Option<&Located<MethodLocation>> {
        self.methods
            .iter()
            .find(|method| method.name == name)
            .map(|method| &method.location)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Discovery {
    pub interfaces: Vec<LocatedInterface>,
    pub functions: BTreeMap<String, Located<Rva>>,
    /// Sets of functions with one and the same code whose places are known only as a set:
    /// which name of a set stands at which of its places is not known, and no code may rely
    /// on it.
    pub look_alikes: Vec<BTreeSet<String>>,
    pub fields: BTreeMap<String, Located<i64>>,
}

impl Discovery {
    pub fn interface(&self, name: &str) -> Option<&LocatedInterface> {
        self.interfaces.iter().find(|interface| interface.name == name)
    }

    /// Whether the place of this function is one of several that could not be told apart.
    pub fn is_look_alike(&self, function: &str) -> bool {
        self.look_alikes.iter().any(|names| names.contains(function))
    }

    /// The place found for `function`, if a build where it is at `known_place` agrees with it:
    /// the same place, or for a look-alike any place where `is_place_of` says that build has a
    /// function of the same set.
    pub fn agreed_place(&self, function: &str, known_place: Rva, is_place_of: impl Fn(&str, Rva) -> bool) -> Option<Rva> {
        let found = *self.functions.get(function)?.as_ref().ok()?;
        let look_alikes = self.look_alikes.iter().find(|names| names.contains(function));
        let agrees = found == known_place || look_alikes.is_some_and(|names| names.iter().any(|name| is_place_of(name, found)));
        agrees.then_some(found)
    }
}

pub fn discover(image: &Image<'_>, description: &Description) -> Discovery {
    let mut shapes = ShapeReader::new(image);
    let interfaces = tables::locate_interfaces(&mut shapes, &description.interfaces);
    let located = functions::locate_functions(&mut shapes, description, &interfaces);
    let fields = fields::read_fields(&mut shapes, &description.fields, &interfaces, &located.functions);
    Discovery {
        interfaces,
        functions: located.functions,
        look_alikes: located.look_alikes,
        fields,
    }
}

#[cfg(test)]
mod tests;
