//! Work the game asked for and the layer could not record: left out of the picture, counted
//! by its reason with the first place in the game it came from. Nothing stands behind the
//! layer, so such work is neither handed on nor the end of the run. A row goes with the
//! code that records its work.
use crate::report::count_name_kept_once;
use std::collections::BTreeMap;
use std::fmt::Display;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// A reason may say itself with what it read, so the reasons are not bounded by the game's
/// code alone: beyond this many, work left out is counted in one row.
const REASONS_KEPT: usize = 256;

struct Reason {
    count: u64,
    /// Where the first piece of work left out for it came from; nothing where that is not known.
    first_place: Option<usize>,
}

/// The work of one kind (draws, dispatches) that was left out.
pub struct LeftOut {
    reasons: Mutex<BTreeMap<String, Reason>>,
    all: AtomicU64,
    beyond_the_reasons_kept: AtomicU64,
}

impl LeftOut {
    pub const fn new() -> Self {
        Self {
            reasons: Mutex::new(BTreeMap::new()),
            all: AtomicU64::new(0),
            beyond_the_reasons_kept: AtomicU64::new(0),
        }
    }

    /// One piece of work is left out for `why`; `place` is where in the game it came from.
    pub fn count(&self, why: &dyn Display, place: Option<usize>) {
        self.all.fetch_add(1, Ordering::Relaxed);
        let why = why.to_string();
        let mut reasons = self.reasons.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if reasons.len() >= REASONS_KEPT && !reasons.contains_key(&why) {
            self.beyond_the_reasons_kept.fetch_add(1, Ordering::Relaxed);
            return;
        }
        reasons
            .entry(why)
            .or_insert(Reason {
                count: 0,
                first_place: place,
            })
            .count += 1;
    }

    /// The rows of a report: all of `kind` (as "DRAWS") left out, then each reason. `said`
    /// says a place.
    pub fn rows(&self, kind: &str, said: impl Fn(usize) -> String) -> Vec<(&'static str, u64)> {
        let mut rows = vec![(
            count_name_kept_once(format!("{kind} LEFT OUT (each reason below, with the first place it came from)")),
            self.all.load(Ordering::Relaxed),
        )];
        let reasons = self.reasons.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        rows.extend(reasons.iter().map(|(why, reason)| {
            let place = reason.first_place.map_or_else(|| "a place not known".to_string(), &said);
            (count_name_kept_once(format!("left out: {why} (first at {place})")), reason.count)
        }));
        rows.push((
            count_name_kept_once(format!("{kind} left out for more reasons than rows are kept")),
            self.beyond_the_reasons_kept.load(Ordering::Relaxed),
        ));
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(place: usize) -> String {
        format!("+{place:#x}")
    }

    #[test]
    fn work_left_out_is_counted_by_its_reason_with_the_first_place_it_came_from() {
        let left_out = LeftOut::new();
        left_out.count(&"no program is bound", Some(0x10));
        left_out.count(&"no program is bound", Some(0x20));
        left_out.count(&"the targets were not read", None);
        let rows = left_out.rows("DRAWS", said);
        assert_eq!(rows[0].1, 3);
        assert!(rows.contains(&("left out: no program is bound (first at +0x10)", 2)));
        assert!(rows.contains(&("left out: the targets were not read (first at a place not known)", 1)));
    }

    #[test]
    fn beyond_the_reasons_kept_work_left_out_is_counted_in_one_row() {
        let left_out = LeftOut::new();
        for reason in 0..REASONS_KEPT + 3 {
            left_out.count(&format_args!("reason {reason}"), None);
        }
        left_out.count(&"reason 0", None);
        let rows = left_out.rows("DISPATCHES", said);
        assert_eq!(rows[0].1, REASONS_KEPT as u64 + 4);
        assert_eq!(rows.last().unwrap().1, 3);
        assert_eq!(rows.len(), REASONS_KEPT + 2);
        assert!(rows.contains(&("left out: reason 0 (first at a place not known)", 2)));
    }
}
