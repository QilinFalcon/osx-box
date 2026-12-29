//! The slots of a table that held another record than the one read as their source, by what
//! the layer read of them, each kind with its first case: rows of the heap's report that
//! say where the layer reads the game wrong. They go when the count they explain is 0.
use crate::report::count_name_kept_once;
use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

/// The kinds are bounded by the game's layouts, not by this code: beyond this many, the
/// slots are counted in one row.
const KINDS_KEPT: usize = 48;

struct Kind {
    count: u64,
    first_case: String,
}

static KINDS: Mutex<BTreeMap<String, Kind>> = Mutex::new(BTreeMap::new());
const BEYOND: &str = "more kinds than rows are kept";

/// One such slot of `kind`; `case` says this one, and is kept for the first of a kind.
pub(super) fn note(kind: String, case: impl FnOnce() -> String) {
    let mut kinds = KINDS.lock().unwrap_or_else(PoisonError::into_inner);
    let kind = if kinds.len() >= KINDS_KEPT && !kinds.contains_key(&kind) {
        BEYOND.to_string()
    } else {
        kind
    };
    let kept = kinds.entry(kind).or_insert_with(|| Kind {
        count: 0,
        first_case: case(),
    });
    kept.count += 1;
}

pub(super) fn rows(counts: &mut Vec<(&'static str, u64)>) {
    let kinds = KINDS.lock().unwrap_or_else(PoisonError::into_inner);
    counts.extend(kinds.iter().map(|(kind, kept)| {
        let name = format!("slots of another record than their source: {kind} (first: {})", kept.first_case);
        (count_name_kept_once(name), kept.count)
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kind_is_counted_with_its_first_case_and_kinds_beyond_the_rows_kept_in_one_row() {
        for number in 0..KINDS_KEPT + 2 {
            note(format!("kind {number:02}"), || format!("case {number}"));
        }
        note("kind 00".to_string(), || "a later case".to_string());
        let mut counts = Vec::new();
        rows(&mut counts);
        assert_eq!(counts.len(), KINDS_KEPT + 1);
        assert!(counts.contains(&("slots of another record than their source: kind 00 (first: case 0)", 2)));
        let beyond = counts.iter().find(|(name, _)| name.contains(BEYOND)).unwrap();
        assert_eq!(beyond.1, 2);
    }
}
