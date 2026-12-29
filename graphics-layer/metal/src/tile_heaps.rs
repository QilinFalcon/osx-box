//! Which tiles of which heap are whose: the bookkeeping of the memory the levels of streamed
//! textures stand on. No Metal object here; `native/metal4_tile_heaps.m` makes a heap when this
//! says one is needed, and lets it go when this says it is empty.
//!
//! A heap is made whole, so there is not one heap of a guessed size but heaps of one size,
//! begun as the tiles run out and ended when their last tile comes back. Tiles are taken in
//! runs, one run for a level (or for a texture's tail): the first run of free tiles that is
//! long enough, in the heap begun earliest.
//!
//! The caller gives a run back only when the last list that could read its level has run; a
//! heap that is empty then is read by nobody and may go.

/// A heap of tiles, by the place this bookkeeping keeps it at. A place is used again after
/// its heap has ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TileHeapNumber(pub u32);

/// Tiles that follow each other in one heap.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TileRun {
    pub heap: TileHeapNumber,
    pub first_tile: u32,
    pub tile_count: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TilesTaken {
    pub run: TileRun,
    /// The run is the first of a heap that does not exist yet: it has to be made before the
    /// run is used, and where it cannot be, `the_heap_could_not_be_made` takes the run back.
    pub begins_a_heap: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoTiles {
    /// No run of no tiles.
    NoneAsked,
    /// More tiles in one run than a heap has.
    MoreThanAHeapHolds,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeapAfterAGivingBack {
    StillHoldsTiles,
    /// Every tile of the heap is free: the heap has ended here and its Metal object may go.
    Empty,
}

/// The free tiles of one heap: runs in rising order, no two touching.
#[derive(Clone, Debug, PartialEq, Eq)]
struct FreeTiles(Vec<(u32, u32)>);

impl FreeTiles {
    fn take(&mut self, tile_count: u32) -> Option<u32> {
        let at = self.0.iter().position(|(_, count)| *count >= tile_count)?;
        let (first, count) = self.0[at];
        if count == tile_count {
            self.0.remove(at);
        } else {
            self.0[at] = (first + tile_count, count - tile_count);
        }
        Some(first)
    }

    fn give_back(&mut self, first_tile: u32, tile_count: u32) {
        let at = self.0.partition_point(|(first, _)| *first < first_tile);
        self.0.insert(at, (first_tile, tile_count));
        if at + 1 < self.0.len() && self.0[at].0 + self.0[at].1 == self.0[at + 1].0 {
            self.0[at].1 += self.0[at + 1].1;
            self.0.remove(at + 1);
        }
        if at > 0 && self.0[at - 1].0 + self.0[at - 1].1 == self.0[at].0 {
            self.0[at - 1].1 += self.0[at].1;
            self.0.remove(at);
        }
    }
}

#[derive(Clone, Debug)]
pub struct TileHeaps {
    tiles_in_a_heap: u32,
    /// By heap number; nothing where no heap is.
    heaps: Vec<Option<FreeTiles>>,
}

impl TileHeaps {
    pub fn new(tiles_in_a_heap: u32) -> Self {
        Self {
            tiles_in_a_heap,
            heaps: Vec::new(),
        }
    }

    pub fn tiles_in_a_heap(&self) -> u32 {
        self.tiles_in_a_heap
    }

    /// How many heaps there are now.
    pub fn heap_count(&self) -> usize {
        self.heaps.iter().flatten().count()
    }

    pub fn take(&mut self, tile_count: u32) -> Result<TilesTaken, NoTiles> {
        if tile_count == 0 {
            return Err(NoTiles::NoneAsked);
        }
        if tile_count > self.tiles_in_a_heap {
            return Err(NoTiles::MoreThanAHeapHolds);
        }
        let run_in = |heap: usize, first_tile| TileRun {
            heap: TileHeapNumber(heap as u32),
            first_tile,
            tile_count,
        };
        for (number, heap) in self.heaps.iter_mut().enumerate() {
            if let Some(first_tile) = heap.as_mut().and_then(|free| free.take(tile_count)) {
                return Ok(TilesTaken {
                    run: run_in(number, first_tile),
                    begins_a_heap: false,
                });
            }
        }
        let mut free = FreeTiles(vec![(0, self.tiles_in_a_heap)]);
        let first_tile = free.take(tile_count).expect("a heap holds the run");
        let number = match self.heaps.iter().position(Option::is_none) {
            Some(place) => place,
            None => {
                self.heaps.push(None);
                self.heaps.len() - 1
            }
        };
        self.heaps[number] = Some(free);
        Ok(TilesTaken {
            run: run_in(number, first_tile),
            begins_a_heap: true,
        })
    }

    /// For a run that began a heap the device then refused: the heap is no heap and the run
    /// is nobody's.
    ///
    /// # Panics
    /// If other tiles of the heap are taken: such a heap was made.
    pub fn the_heap_could_not_be_made(&mut self, begun_with: TileRun) {
        assert_eq!(
            self.give_back(begun_with),
            HeapAfterAGivingBack::Empty,
            "a heap that was not made has no other run"
        );
    }

    /// Takes a run back. The caller has made sure nothing reads its tiles any more.
    ///
    /// # Panics
    /// If the run is of no heap of this bookkeeping.
    pub fn give_back(&mut self, run: TileRun) -> HeapAfterAGivingBack {
        let heap = self
            .heaps
            .get_mut(run.heap.0 as usize)
            .expect("the run is of a heap of this bookkeeping");
        let free = heap.as_mut().expect("the run is of a heap that has not ended");
        free.give_back(run.first_tile, run.tile_count);
        if free.0 == [(0, self.tiles_in_a_heap)] {
            *heap = None;
            HeapAfterAGivingBack::Empty
        } else {
            HeapAfterAGivingBack::StillHoldsTiles
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(heap: u32, first_tile: u32, tile_count: u32) -> TileRun {
        TileRun {
            heap: TileHeapNumber(heap),
            first_tile,
            tile_count,
        }
    }

    #[test]
    fn the_first_run_begins_a_heap_and_the_next_ones_follow_in_it() {
        let mut heaps = TileHeaps::new(8);
        assert_eq!(
            heaps.take(3),
            Ok(TilesTaken {
                run: run(0, 0, 3),
                begins_a_heap: true
            })
        );
        assert_eq!(
            heaps.take(5),
            Ok(TilesTaken {
                run: run(0, 3, 5),
                begins_a_heap: false
            })
        );
        assert_eq!(heaps.heap_count(), 1);
    }

    #[test]
    fn a_run_that_does_not_fit_what_is_free_begins_the_next_heap() {
        let mut heaps = TileHeaps::new(8);
        heaps.take(6).unwrap();
        assert_eq!(
            heaps.take(4),
            Ok(TilesTaken {
                run: run(1, 0, 4),
                begins_a_heap: true
            })
        );
        // The two tiles left in the first heap are still found.
        assert_eq!(heaps.take(2).map(|taken| taken.run), Ok(run(0, 6, 2)));
    }

    #[test]
    fn tiles_given_back_are_taken_again_and_runs_that_touch_grow_together() {
        let mut heaps = TileHeaps::new(8);
        let first = heaps.take(2).unwrap().run;
        let second = heaps.take(2).unwrap().run;
        let third = heaps.take(2).unwrap().run;
        heaps.take(2).unwrap();
        assert_eq!(heaps.give_back(first), HeapAfterAGivingBack::StillHoldsTiles);
        assert_eq!(heaps.give_back(third), HeapAfterAGivingBack::StillHoldsTiles);
        // Two free runs of two that do not touch: three tiles go to a new heap.
        assert_eq!(heaps.take(3).map(|taken| taken.run.heap), Ok(TileHeapNumber(1)));
        assert_eq!(heaps.give_back(second), HeapAfterAGivingBack::StillHoldsTiles);
        // Now the six in front are one run.
        assert_eq!(heaps.take(6).map(|taken| taken.run), Ok(run(0, 0, 6)));
    }

    #[test]
    fn a_heap_ends_with_its_last_tile_and_its_place_is_used_again() {
        let mut heaps = TileHeaps::new(4);
        let first = heaps.take(4).unwrap().run;
        let second = heaps.take(1).unwrap().run;
        assert_eq!(heaps.give_back(first), HeapAfterAGivingBack::Empty);
        assert_eq!(heaps.heap_count(), 1);
        assert_eq!(
            heaps.take(4),
            Ok(TilesTaken {
                run: run(0, 0, 4),
                begins_a_heap: true
            })
        );
        assert_eq!(heaps.give_back(second), HeapAfterAGivingBack::Empty);
    }

    #[test]
    fn a_heap_the_device_refused_is_no_heap() {
        let mut heaps = TileHeaps::new(4);
        let taken = heaps.take(3).unwrap();
        assert!(taken.begins_a_heap);
        heaps.the_heap_could_not_be_made(taken.run);
        assert_eq!(heaps.heap_count(), 0);
        // The next asking begins it anew, so the device is asked again.
        assert_eq!(heaps.take(3), Ok(taken));
    }

    #[test]
    fn no_run_of_no_tiles_and_none_longer_than_a_heap() {
        let mut heaps = TileHeaps::new(4);
        assert_eq!(heaps.take(0), Err(NoTiles::NoneAsked));
        assert_eq!(heaps.take(5), Err(NoTiles::MoreThanAHeapHolds));
        assert_eq!(heaps.heap_count(), 0);
    }
}
