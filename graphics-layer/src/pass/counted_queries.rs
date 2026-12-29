//! The queries open on one thread, and where the passes of the layer count for them.
//!
//! Metal counts into one place at a time, and the game's queries overlap (one around a whole
//! list of others). So a pass of the layer that draws while queries are open counts at one
//! place of its own, a stretch, and the count of a query is the sum of the stretches between
//! its begin and its end. Every begin and end ends the pass of the layer in front of it
//! (`crate::live::occlusion_counts`), so the queries open do not change inside a pass and one
//! place a pass is enough.
//!
//! A query is carried whole when every pass of the layer that drew between its begin and its
//! end counted. Otherwise it says why not, and its count is not to be used: a count too small
//! makes things vanish. (A draw that is in no pass of the layer does not exist: the game's
//! own draw ends the run at its list.)
use super::bound::ResourceObject;
use super::host::ListObject;

/// A query as the game names it to its list: a slot of a heap of queries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct QueryOfAHeap {
    pub heap: usize,
    pub slot: u32,
}

/// What a query asks about the samples that pass between its begin and its end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueryAsks {
    HowManySamples,
    WhetherAnySample,
}

impl QueryAsks {
    /// By the kind the game hands its list with a query: the console's numbers, of which
    /// the game's maker of a set of queries uses 0 for a set that counts samples (read in
    /// the one build that exists). Nothing for a kind that asks nothing about samples.
    pub fn of_the_kind(kind: u32) -> Option<Self> {
        match kind {
            0 => Some(QueryAsks::HowManySamples),
            1 => Some(QueryAsks::WhetherAnySample),
            _ => None,
        }
    }
}

/// The game has the results of the queries of `heap` from the slot `first` on written:
/// `count` numbers of 64 bits, one a query, into the buffer `target` from `byte_offset` on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Resolve {
    pub heap: usize,
    pub kind: u32,
    pub first: u32,
    pub count: u32,
    pub target: ResourceObject,
    pub byte_offset: u64,
}

/// What the game asks one of its lists about queries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AskedOfQueries {
    Begins { query: QueryOfAHeap, kind: u32 },
    Ends { query: QueryOfAHeap, kind: u32 },
    Resolved(Resolve),
}

/// Why the stretches of a query are not its count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotCarried {
    /// A pass of the layer drew for it and had no place to count at: none was free, or the
    /// layer's library gave no counts.
    NoPlaceToCountAt,
    /// It asks only whether any sample passed.
    AsksWhetherAnySample,
    /// It ended on a thread or a list that had not seen it begin.
    EndedWithoutABegin,
    /// It was resolved without an end since it was resolved last.
    ResolvedWithoutAnEnd,
}

impl NotCarried {
    pub const ALL: [NotCarried; 4] = [
        NotCarried::NoPlaceToCountAt,
        NotCarried::AsksWhetherAnySample,
        NotCarried::EndedWithoutABegin,
        NotCarried::ResolvedWithoutAnEnd,
    ];

    /// Its place in `ALL`.
    pub fn index(self) -> usize {
        self as usize
    }

    pub fn said_shortly(self) -> &'static str {
        match self {
            NotCarried::NoPlaceToCountAt => "no place to count at",
            NotCarried::AsksWhetherAnySample => "asks whether any sample",
            NotCarried::EndedWithoutABegin => "ended without a begin",
            NotCarried::ResolvedWithoutAnEnd => "resolved without an end",
        }
    }
}

/// A query that has ended: the places of its stretches, or why they are not its count.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EndedQuery<Place> {
    pub stretches: Vec<Place>,
    pub not_carried: Option<NotCarried>,
}

impl<Place> EndedQuery<Place> {
    /// What the query counted, once the GPU has finished its passes: the sum of what its
    /// stretches hold. `counted_at` reads a place.
    pub fn count(&self, counted_at: impl Fn(&Place) -> u64) -> Result<u64, NotCarried> {
        match self.not_carried {
            Some(why) => Err(why),
            None => Ok(self.stretches.iter().map(counted_at).sum()),
        }
    }

    pub fn not_carried(why: NotCarried) -> Self {
        Self {
            stretches: Vec::new(),
            not_carried: Some(why),
        }
    }
}

#[derive(Debug)]
struct OpenQuery<Place> {
    list: ListObject,
    query: QueryOfAHeap,
    ended: EndedQuery<Place>,
}

/// The queries open on one thread. `Place` is whatever holds a place of the counts; a
/// stretch of several queries is held by each of them.
#[derive(Debug)]
pub struct OpenQueries<Place> {
    open: Vec<OpenQuery<Place>>,
}

impl<Place> Default for OpenQueries<Place> {
    fn default() -> Self {
        Self { open: Vec::new() }
    }
}

impl<Place: Clone> OpenQueries<Place> {
    /// The game begins `query` on `list`. A query of the same name still open on the list is
    /// dropped.
    pub fn begin(&mut self, list: ListObject, query: QueryOfAHeap, asks: QueryAsks) {
        self.open.retain(|open| (open.list, open.query) != (list, query));
        self.open.push(OpenQuery {
            list,
            query,
            ended: EndedQuery {
                stretches: Vec::new(),
                not_carried: (asks == QueryAsks::WhetherAnySample).then_some(NotCarried::AsksWhetherAnySample),
            },
        });
    }

    /// A pass of the layer is about to record its first draw for `list`: the place its
    /// samples are to be counted at, if a query open on the list is still carried.
    /// `take_a_place` gives a free place that holds zero, or nothing when there is none.
    pub fn place_for_a_pass_on(&mut self, list: ListObject, take_a_place: impl FnOnce() -> Option<Place>) -> Option<Place> {
        let mut carried = self
            .open
            .iter_mut()
            .filter(|open| open.list == list && open.ended.not_carried.is_none())
            .peekable();
        carried.peek()?;
        let place = take_a_place();
        for open in carried {
            match &place {
                Some(place) => open.ended.stretches.push(place.clone()),
                None => open.ended.not_carried = Some(NotCarried::NoPlaceToCountAt),
            }
        }
        place
    }

    /// The game ends `query` on `list`.
    pub fn end(&mut self, list: ListObject, query: QueryOfAHeap) -> EndedQuery<Place> {
        let Some(at) = self.open.iter().position(|open| (open.list, open.query) == (list, query)) else {
            return EndedQuery::not_carried(NotCarried::EndedWithoutABegin);
        };
        self.open.remove(at).ended
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: ListObject = ListObject(0x10);
    const OTHER_LIST: ListObject = ListObject(0x20);
    const OUTER: QueryOfAHeap = QueryOfAHeap { heap: 0x900, slot: 0 };
    const INNER: QueryOfAHeap = QueryOfAHeap { heap: 0x900, slot: 1 };

    /// Gives the places 0, 1, 2 and so on.
    fn next_of(given: &mut u32) -> impl FnOnce() -> Option<u32> {
        move || {
            *given += 1;
            Some(*given - 1)
        }
    }

    fn begin(queries: &mut OpenQueries<u32>, list: ListObject, query: QueryOfAHeap) {
        queries.begin(list, query, QueryAsks::HowManySamples);
    }

    #[test]
    fn a_query_around_others_holds_their_stretches_and_those_between_them() {
        let mut queries = OpenQueries::default();
        let mut given = 0;
        begin(&mut queries, LIST, OUTER);
        assert_eq!(queries.place_for_a_pass_on(LIST, next_of(&mut given)), Some(0));
        begin(&mut queries, LIST, INNER);
        assert_eq!(queries.place_for_a_pass_on(LIST, next_of(&mut given)), Some(1));
        assert_eq!(queries.place_for_a_pass_on(LIST, next_of(&mut given)), Some(2));
        let inner = queries.end(LIST, INNER);
        assert_eq!(queries.place_for_a_pass_on(LIST, next_of(&mut given)), Some(3));
        let outer = queries.end(LIST, OUTER);
        assert_eq!((inner.stretches, inner.not_carried), (vec![1, 2], None));
        assert_eq!((outer.stretches, outer.not_carried), (vec![0, 1, 2, 3], None));
    }

    #[test]
    fn a_query_without_a_draw_is_carried_with_no_stretch() {
        let mut queries = OpenQueries::<u32>::default();
        begin(&mut queries, LIST, INNER);
        assert_eq!(
            queries.end(LIST, INNER),
            EndedQuery {
                stretches: vec![],
                not_carried: None
            }
        );
    }

    #[test]
    fn no_place_is_taken_for_a_pass_while_no_query_is_open_on_its_list() {
        let mut queries = OpenQueries::<u32>::default();
        let never = || -> Option<u32> { panic!("a place was taken") };
        assert_eq!(queries.place_for_a_pass_on(LIST, never), None);
        begin(&mut queries, OTHER_LIST, OUTER);
        assert_eq!(queries.place_for_a_pass_on(LIST, never), None);
        queries.end(OTHER_LIST, OUTER);
        assert_eq!(queries.place_for_a_pass_on(OTHER_LIST, never), None);
    }

    #[test]
    fn without_a_free_place_every_query_open_on_the_list_is_not_carried_and_asks_for_no_further_place() {
        let mut queries = OpenQueries::<u32>::default();
        begin(&mut queries, LIST, OUTER);
        begin(&mut queries, LIST, INNER);
        assert_eq!(queries.place_for_a_pass_on(LIST, || None), None);
        assert_eq!(
            queries.place_for_a_pass_on(LIST, || -> Option<u32> { panic!("a place was taken") }),
            None
        );
        for query in [INNER, OUTER] {
            assert_eq!(queries.end(LIST, query).not_carried, Some(NotCarried::NoPlaceToCountAt));
        }
    }

    #[test]
    fn a_query_that_asks_whether_any_sample_passed_is_not_carried_and_takes_no_place() {
        let mut queries = OpenQueries::<u32>::default();
        queries.begin(LIST, INNER, QueryAsks::WhetherAnySample);
        assert_eq!(
            queries.place_for_a_pass_on(LIST, || -> Option<u32> { panic!("a place was taken") }),
            None
        );
        assert_eq!(queries.end(LIST, INNER).not_carried, Some(NotCarried::AsksWhetherAnySample));
    }

    #[test]
    fn an_end_on_a_list_that_saw_no_begin_is_not_carried_and_leaves_the_open_one_open() {
        let mut queries = OpenQueries::<u32>::default();
        begin(&mut queries, LIST, INNER);
        assert_eq!(queries.end(OTHER_LIST, INNER).not_carried, Some(NotCarried::EndedWithoutABegin));
        assert_eq!(queries.end(LIST, INNER).not_carried, None);
    }

    #[test]
    fn a_carried_query_counted_the_sum_of_its_stretches_and_another_says_why_not() {
        let counts = [3, 0, 40];
        let counted_at = |place: &usize| counts[*place];
        let carried = EndedQuery {
            stretches: vec![0, 2],
            not_carried: None,
        };
        let not_carried = EndedQuery {
            stretches: vec![0, 2],
            not_carried: Some(NotCarried::NoPlaceToCountAt),
        };
        assert_eq!(carried.count(counted_at), Ok(43));
        assert_eq!(not_carried.count(counted_at), Err(NotCarried::NoPlaceToCountAt));
    }

    #[test]
    fn every_reason_stands_at_its_index() {
        for (at, why) in NotCarried::ALL.into_iter().enumerate() {
            assert_eq!(why.index(), at);
        }
    }

    #[test]
    fn a_query_begun_again_before_its_end_starts_anew() {
        let mut queries = OpenQueries::default();
        let mut given = 0;
        begin(&mut queries, LIST, INNER);
        queries.place_for_a_pass_on(LIST, next_of(&mut given));
        begin(&mut queries, LIST, INNER);
        queries.place_for_a_pass_on(LIST, next_of(&mut given));
        assert_eq!(queries.end(LIST, INNER).stretches, vec![1]);
    }
}

#[cfg(test)]
mod kinds {
    use super::QueryAsks;

    #[test]
    fn only_the_two_kinds_about_samples_ask_something_of_the_counts() {
        assert_eq!(QueryAsks::of_the_kind(0), Some(QueryAsks::HowManySamples));
        assert_eq!(QueryAsks::of_the_kind(1), Some(QueryAsks::WhetherAnySample));
        assert_eq!([2, 3, 4].map(QueryAsks::of_the_kind), [None; 3]);
    }
}
