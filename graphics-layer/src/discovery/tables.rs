//! Finds each interface's method table: the run of code pointers whose targets line up with
//! the interface's methods.
use super::alignment::{AlignedPair, align};
use super::{Located, LocatedInterface, LocatedMethod, MethodLocation, NotLocated};
use crate::description::InterfaceDescription;
use crate::image::{PointerRun, Rva};
use crate::shape::{ShapeHash, ShapeReader, prefix_hash_of_function};
use graphics_layer_metal::fast_hash::{Map as HashMap, Set as HashSet};

/// A table is taken for an interface only if at least this share of the methods line up with it.
const LEAST_ALIGNED_SHARE: (usize, usize) = (3, 4);

fn least_aligned_count(method_count: usize) -> usize {
    (method_count * LEAST_ALIGNED_SHARE.0).div_ceil(LEAST_ALIGNED_SHARE.1)
}

struct Candidate<'run> {
    run: &'run PointerRun,
    pairs: Vec<AlignedPair>,
}

/// The deep hash of every target, or nothing when too few targets even start like a method of
/// the interface. That first test reads a few instructions per target; deep hashes read whole functions.
fn hashes_of_run(
    shapes: &mut ShapeReader<'_, '_>,
    run: &PointerRun,
    wanted_prefixes: &HashSet<ShapeHash>,
    least: usize,
) -> Option<Vec<Option<ShapeHash>>> {
    let image = shapes.image();
    let starts_like_a_method = |target: &&Rva| prefix_hash_of_function(image, **target).is_some_and(|hash| wanted_prefixes.contains(&hash));
    if run.targets.iter().filter(starts_like_a_method).count() < least {
        return None;
    }
    Some(run.targets.iter().map(|target| shapes.deep_hash(*target)).collect())
}

/// The run that lines up with most methods, if no other run does equally well.
fn best_candidate<'run>(
    shapes: &mut ShapeReader<'_, '_>,
    interface: &InterfaceDescription,
    runs: &'run [PointerRun],
) -> Located<Candidate<'run>> {
    let wanted: Vec<Option<ShapeHash>> = interface.methods.iter().map(|method| Some(method.deep_hash)).collect();
    let wanted_prefixes: HashSet<ShapeHash> = interface.methods.iter().map(|method| method.prefix_hash).collect();
    let least = least_aligned_count(wanted.len());
    let mut best: Option<Candidate<'run>> = None;
    let mut best_count_seen_times = 0;
    for run in runs.iter().filter(|run| run.targets.len() >= least) {
        let Some(run_hashes) = hashes_of_run(shapes, run, &wanted_prefixes, least) else {
            continue;
        };
        let pairs = align(&wanted, &run_hashes);
        let best_count = best.as_ref().map_or(0, |candidate| candidate.pairs.len());
        if pairs.len() > best_count {
            best = Some(Candidate { run, pairs });
            best_count_seen_times = 1;
        } else if pairs.len() == best_count {
            best_count_seen_times += 1;
        }
    }
    let best = best.ok_or(NotLocated::NoCandidate)?;
    if best.pairs.len() < least {
        return Err(NotLocated::TooFewMethodsAligned {
            aligned_count: best.pairs.len(),
            method_count: wanted.len(),
        });
    }
    if best_count_seen_times > 1 {
        return Err(NotLocated::Ambiguous {
            candidate_count: best_count_seen_times,
        });
    }
    Ok(best)
}

/// A pair is sure of its place when a method declared next to it lines up next to it too.
fn has_aligned_neighbour(pairs: &[AlignedPair], position: usize) -> bool {
    let pair = pairs[position];
    let is_adjacent =
        |other: &AlignedPair| other.left_index.abs_diff(pair.left_index) == 1 && other.right_index.abs_diff(pair.right_index) == 1;
    let previous = position.checked_sub(1).map(|index| &pairs[index]);
    previous.is_some_and(is_adjacent) || pairs.get(position + 1).is_some_and(is_adjacent)
}

fn locate_methods(interface: &InterfaceDescription, candidate: &Candidate<'_>) -> Vec<LocatedMethod> {
    let mut locations: Vec<Located<MethodLocation>> = vec![Err(NotLocated::CodeDiffers); interface.methods.len()];
    for (position, pair) in candidate.pairs.iter().enumerate() {
        locations[pair.left_index] = if has_aligned_neighbour(&candidate.pairs, position) {
            Ok(MethodLocation {
                table_entry: candidate.run.entry_rva(pair.right_index),
                code: candidate.run.targets[pair.right_index],
            })
        } else {
            Err(NotLocated::NoAlignedNeighbour)
        };
    }
    let named = interface.methods.iter().zip(locations);
    named
        .map(|(method, location)| LocatedMethod {
            name: method.name.clone(),
            location,
        })
        .collect()
}

fn all_methods_not_located(interface: &InterfaceDescription) -> Vec<LocatedMethod> {
    let not_located = |method: &crate::description::MethodDescription| LocatedMethod {
        name: method.name.clone(),
        location: Err(NotLocated::InterfaceNotLocated),
    };
    interface.methods.iter().map(not_located).collect()
}

/// No table entry may belong to two interfaces: such an entry is refused for both.
fn refuse_entries_claimed_twice(interfaces: &mut [LocatedInterface]) {
    let mut claim_count: HashMap<Rva, usize> = HashMap::default();
    let located = interfaces
        .iter()
        .flat_map(|interface| &interface.methods)
        .filter_map(|method| method.location.as_ref().ok());
    located.for_each(|location| *claim_count.entry(location.table_entry).or_default() += 1);
    for method in interfaces.iter_mut().flat_map(|interface| &mut interface.methods) {
        if method
            .location
            .as_ref()
            .is_ok_and(|location| claim_count[&location.table_entry] > 1)
        {
            method.location = Err(NotLocated::ClaimedTwice);
        }
    }
}

pub(super) fn locate_interfaces(shapes: &mut ShapeReader<'_, '_>, interfaces: &[InterfaceDescription]) -> Vec<LocatedInterface> {
    let shortest_table = interfaces
        .iter()
        .map(|interface| least_aligned_count(interface.methods.len()))
        .min()
        .unwrap_or(usize::MAX);
    let runs = shapes.image().code_pointer_runs(shortest_table.max(1));
    let mut located: Vec<LocatedInterface> = interfaces
        .iter()
        .map(|interface| {
            let methods = match best_candidate(shapes, interface, &runs) {
                Ok(candidate) => locate_methods(interface, &candidate),
                Err(_) => all_methods_not_located(interface),
            };
            LocatedInterface {
                name: interface.name.clone(),
                methods,
            }
        })
        .collect();
    refuse_entries_claimed_twice(&mut located);
    located
}
