//! One list of the game as the parts its waits cut it into. A command buffer cannot wait in its
//! middle, so what stands behind a wait is a commit of its own.

use super::value_wait::{ValueWait, ValueWrite};

/// The work between two waits, with the waits in front of it and the values written behind it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListPart<W> {
    pub waits: Vec<ValueWait>,
    pub work: Vec<W>,
    pub writes: Vec<ValueWrite>,
}

impl<W> Default for ListPart<W> {
    fn default() -> Self {
        Self {
            waits: Vec::new(),
            work: Vec::new(),
            writes: Vec::new(),
        }
    }
}

/// What the game records into one list, in its order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListInParts<W> {
    closed: Vec<ListPart<W>>,
    open: ListPart<W>,
}

impl<W> Default for ListInParts<W> {
    fn default() -> Self {
        Self {
            closed: Vec::new(),
            open: ListPart::default(),
        }
    }
}

impl<W> ListInParts<W> {
    pub fn work(&mut self, work: W) {
        self.open.work.push(work);
    }

    /// Written once all work recorded so far has run. Work recorded after it into the same part
    /// delays it to the part's end, which only a list of another queue could notice: it waits a
    /// little longer. No list waits for itself that way, since a wait begins a new part.
    pub fn write_behind_the_work(&mut self, write: ValueWrite) {
        self.open.writes.push(write);
    }

    pub fn wait(&mut self, wait: ValueWait) {
        if !self.open.work.is_empty() || !self.open.writes.is_empty() {
            self.closed.push(std::mem::take(&mut self.open));
        }
        self.open.waits.push(wait);
    }

    pub fn holds_work(&self) -> bool {
        !self.open.work.is_empty() || self.closed.iter().any(|part| !part.work.is_empty())
    }

    /// The parts in their order; none for a list that holds nothing.
    pub fn into_parts(mut self) -> Vec<ListPart<W>> {
        let ListPart { waits, work, writes } = &self.open;
        if !waits.is_empty() || !work.is_empty() || !writes.is_empty() {
            self.closed.push(self.open);
        }
        self.closed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::submission::value_wait::{Comparison, ValuePlace, ValueSize, WrittenValue};

    const PLACE: ValuePlace = ValuePlace {
        address: 0x2000,
        size: ValueSize::EightBytes,
    };

    fn wait(reference: u64) -> ValueWait {
        ValueWait {
            place: PLACE,
            comparison: Comparison::GreaterOrEqual,
            mask: u64::MAX,
            reference,
        }
    }

    fn write(value: u64) -> ValueWrite {
        ValueWrite {
            place: PLACE,
            value: WrittenValue::Known(value),
        }
    }

    #[test]
    fn waits_at_the_start_cut_nothing() {
        let mut list = ListInParts::default();
        list.wait(wait(1));
        list.wait(wait(2));
        list.work("draw");
        assert_eq!(
            list.into_parts(),
            [ListPart {
                waits: vec![wait(1), wait(2)],
                work: vec!["draw"],
                writes: vec![]
            }]
        );
    }

    #[test]
    fn a_wait_behind_work_or_behind_a_write_begins_a_part() {
        let mut list = ListInParts::default();
        list.work("a");
        list.write_behind_the_work(write(1));
        list.wait(wait(1));
        list.write_behind_the_work(write(2));
        list.wait(wait(2));
        list.work("b");
        let parts = list.into_parts();
        assert_eq!(parts.len(), 3);
        assert_eq!((&parts[0].work, &parts[0].writes), (&vec!["a"], &vec![write(1)]));
        assert_eq!((&parts[1].waits, &parts[1].writes), (&vec![wait(1)], &vec![write(2)]));
        assert_eq!((&parts[2].waits, &parts[2].work), (&vec![wait(2)], &vec!["b"]));
    }

    #[test]
    fn a_list_that_only_waits_still_waits() {
        let mut list = ListInParts::<&str>::default();
        assert_eq!(list.clone().into_parts(), []);
        list.wait(wait(1));
        assert_eq!(list.into_parts().len(), 1);
    }
}
