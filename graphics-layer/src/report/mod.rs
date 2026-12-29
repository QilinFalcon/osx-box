//! What the layer says of its own work: counts under names, written to the report file again
//! and again. It knows nothing of what is counted, and nothing of a host.
pub mod tally;

use std::collections::BTreeSet;
use std::sync::Mutex;

/// A name of a count that is put together while the process runs, as text that lives as long
/// as the process: kept once, however often it is asked for. For names that are few; a report
/// is made again and again.
pub fn count_name_kept_once(name: String) -> &'static str {
    static KEPT: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
    let mut kept = KEPT.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    match kept.get(name.as_str()) {
        Some(known) => known,
        None => {
            let name: &'static str = Box::leak(name.into_boxed_str());
            kept.insert(name);
            name
        }
    }
}

/// One part of the report: counts under names, and the first difference where the part is
/// a comparison.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StageReport {
    pub name: String,
    pub counts: Vec<(&'static str, u64)>,
    pub first_difference: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::count_name_kept_once;

    #[test]
    fn a_name_put_together_twice_is_kept_once() {
        let first = count_name_kept_once(format!("refused: {}", 7));
        let again = count_name_kept_once(format!("refused: {}", 7));
        assert_eq!(first, "refused: 7");
        assert!(std::ptr::eq(first, again));
        assert!(!std::ptr::eq(first, count_name_kept_once("refused: 8".to_string())));
    }
}
