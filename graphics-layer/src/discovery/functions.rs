//! Finds the directly called functions: by shape first, then by who calls whom.
use super::{Located, LocatedInterface, NotLocated};
use crate::description::{CallEdge, CodeName, Description, FunctionDescription};
use crate::image::Rva;
use crate::shape::{ShapeHash, ShapeReader, prefix_hash_of_function};
use std::collections::{BTreeMap, BTreeSet};
use graphics_layer_metal::fast_hash::{Map as HashMap, Set as HashSet};

/// Every listed function whose first instructions look like those of a described function.
fn candidates_by_prefix(shapes: &ShapeReader<'_, '_>, functions: &[FunctionDescription]) -> HashMap<ShapeHash, Vec<Rva>> {
    let wanted: HashSet<ShapeHash> = functions.iter().map(|function| function.prefix_hash).collect();
    let mut by_prefix: HashMap<ShapeHash, Vec<Rva>> = HashMap::default();
    let image = shapes.image();
    for chunk in image.function_chunks() {
        if let Some(prefix_hash) = prefix_hash_of_function(image, chunk.start).filter(|hash| wanted.contains(hash)) {
            by_prefix.entry(prefix_hash).or_default().push(chunk.start);
        }
    }
    by_prefix
}

fn outside_targets(shapes: &mut ShapeReader<'_, '_>, code: Rva) -> BTreeSet<Rva> {
    shapes
        .shape(code)
        .map(|shape| shape.outside_targets().collect())
        .unwrap_or_default()
}

struct Search<'search, 'image, 'bytes> {
    shapes: &'search mut ShapeReader<'image, 'bytes>,
    interfaces: &'search [LocatedInterface],
    edges: &'search [CallEdge],
    /// What each function may still be.
    candidates: BTreeMap<String, BTreeSet<Rva>>,
    /// What each function was shown not to be. Nothing comes back from here, which is why the search ends.
    refused: BTreeMap<String, BTreeSet<Rva>>,
}

impl Search<'_, '_, '_> {
    fn sole_candidate(&self, function: &str) -> Option<Rva> {
        let candidates = self.candidates.get(function)?;
        (candidates.len() == 1).then(|| candidates.iter().next().copied()).flatten()
    }

    fn located_code(&self, code: &CodeName) -> Option<Rva> {
        match code {
            CodeName::Function(name) => self.sole_candidate(name),
            CodeName::Method { interface, method } => {
                let interface = self.interfaces.iter().find(|located| &located.name == interface)?;
                interface.method(method)?.as_ref().ok().map(|location| location.code)
            }
        }
    }

    /// A located caller says which code its callee can be: its targets with the callee's own
    /// shape. The deep hash is not asked for here: it also changes when something the callee
    /// calls was patched by the loader, and the located caller is the second piece of evidence.
    fn add_callees_of_located_callers(&mut self, functions: &[FunctionDescription]) {
        for edge in self.edges {
            let (Some(caller), Some(callee)) = (
                self.located_code(&edge.caller),
                functions.iter().find(|function| function.name == edge.callee),
            ) else {
                continue;
            };
            let targets = outside_targets(self.shapes, caller);
            let has_callee_shape = |target: &Rva| self.shapes.shape(*target).is_some_and(|shape| shape.own_hash() == callee.own_hash);
            let refused = self.refused.get(&edge.callee);
            let fitting: Vec<Rva> = targets
                .into_iter()
                .filter(has_callee_shape)
                .filter(|target| !refused.is_some_and(|refused| refused.contains(target)))
                .collect();
            self.candidates.entry(edge.callee.clone()).or_default().extend(fitting);
        }
    }

    /// Drops every candidate that contradicts an edge whose other end is located. Says whether anything was dropped.
    fn drop_candidates_against_edges(&mut self) -> bool {
        let mut dropped = false;
        for edge in self.edges {
            if let Some(caller) = self.located_code(&edge.caller) {
                let targets = outside_targets(self.shapes, caller);
                dropped |= self.retain(&edge.callee, |candidate, _| targets.contains(&candidate));
            }
            if let (CodeName::Function(caller), Some(callee)) = (&edge.caller, self.sole_candidate(&edge.callee)) {
                dropped |= self.retain(caller, |candidate, shapes| outside_targets(shapes, candidate).contains(&callee));
            }
        }
        dropped
    }

    fn retain(&mut self, function: &str, mut keep: impl FnMut(Rva, &mut ShapeReader<'_, '_>) -> bool) -> bool {
        let Some(candidates) = self.candidates.get_mut(function) else {
            return false;
        };
        let (kept, dropped): (BTreeSet<Rva>, BTreeSet<Rva>) = candidates.iter().partition(|candidate| keep(**candidate, self.shapes));
        let anything_dropped = !dropped.is_empty();
        *candidates = kept;
        self.refused.entry(function.to_string()).or_default().extend(dropped);
        anything_dropped
    }
}

fn verdict(candidates: &BTreeSet<Rva>) -> Located<Rva> {
    match candidates.len() {
        0 => Err(NotLocated::NoCandidate),
        1 => Ok(*candidates.iter().next().expect("one candidate")),
        candidate_count => Err(NotLocated::Ambiguous { candidate_count }),
    }
}

/// The described functions with one and the same code, for which exactly as many places fit as
/// there are of them and nothing tells those apart: each set of such names. Every place is then
/// surely one of them; only which is which stays open.
fn look_alike_sets(functions: &[FunctionDescription], candidates: &BTreeMap<String, BTreeSet<Rva>>) -> Vec<BTreeSet<String>> {
    let mut by_code: BTreeMap<(u64, u64, u64, &BTreeSet<Rva>), BTreeSet<String>> = BTreeMap::new();
    for function in functions {
        if let Some(places) = candidates.get(&function.name) {
            let code = (function.prefix_hash.0, function.own_hash.0, function.deep_hash.0, places);
            by_code.entry(code).or_default().insert(function.name.clone());
        }
    }
    by_code
        .into_iter()
        .filter(|((_, _, _, places), names)| names.len() > 1 && names.len() == places.len())
        .map(|(_, names)| names)
        .collect()
}

pub(super) struct LocatedFunctions {
    pub functions: BTreeMap<String, Located<Rva>>,
    pub look_alikes: Vec<BTreeSet<String>>,
}

pub(super) fn locate_functions(
    shapes: &mut ShapeReader<'_, '_>,
    description: &Description,
    interfaces: &[LocatedInterface],
) -> LocatedFunctions {
    let by_prefix = candidates_by_prefix(shapes, &description.functions);
    let mut candidates = BTreeMap::new();
    for function in &description.functions {
        let with_prefix = by_prefix.get(&function.prefix_hash).map_or(&[][..], Vec::as_slice);
        let fitting: BTreeSet<Rva> = with_prefix
            .iter()
            .copied()
            .filter(|candidate| shapes.deep_hash(*candidate) == Some(function.deep_hash))
            .collect();
        candidates.insert(function.name.clone(), fitting);
    }
    let mut search = Search {
        shapes,
        interfaces,
        edges: &description.call_edges,
        candidates,
        refused: BTreeMap::new(),
    };
    // A round adds candidates never refused before, or refuses some for good, so this ends.
    loop {
        let located_before = description
            .functions
            .iter()
            .filter(|function| search.sole_candidate(&function.name).is_some())
            .count();
        search.add_callees_of_located_callers(&description.functions);
        let dropped = search.drop_candidates_against_edges();
        let located_after = description
            .functions
            .iter()
            .filter(|function| search.sole_candidate(&function.name).is_some())
            .count();
        if !dropped && located_after == located_before {
            break;
        }
    }
    let mut functions: BTreeMap<String, Located<Rva>> = search
        .candidates
        .iter()
        .map(|(name, candidates)| (name.clone(), verdict(candidates)))
        .collect();
    let look_alikes = look_alike_sets(&description.functions, &search.candidates);
    for names in &look_alikes {
        // The names of a set take its places in the order of the addresses: any order is as
        // right as another, and nothing may depend on it.
        let places = &search.candidates[names.iter().next().expect("a set has names")];
        for (name, place) in names.iter().zip(places) {
            functions.insert(name.clone(), Ok(*place));
        }
    }
    LocatedFunctions { functions, look_alikes }
}
