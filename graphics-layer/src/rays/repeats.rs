//! A count for one run: how many bottom levels the game has built anew of inputs it had built of before.
//!
//! The driver can hand a built bottom level out as bytes and take it in again about forty times faster than
//! it builds one (`docs/todo.md`, 25 Dec). Keeping those bytes pays only for a bottom level that is asked for
//! again: streamed out and in while the game drives round the city. How often that is, nobody has counted.
//! With `GRAPHICS_LAYER_RAYS_COUNT_REPEATS=1` every bottom level that is built (not refitted) gets the key of
//! its inputs (`inputs_key`), and the rows of the layer's report say how many keys were seen before in the
//! run. Nothing is kept and nothing is built another way: the count alone, and what the keys cost.
//!
//! Counted apart:
//! - bottom levels that are never refitted and those that may be: only the first can be trusted (the key of
//!   the others may be of vertices the GPU has not written yet);
//! - of the never refitted, those the game loaded ready-made;
//! - a bottom level built at an address where one of the same key still stood: no cache is needed for that
//!   one, the build could have been left out;
//! - what caches of three sizes would have served, with the least recently used going first. They hold no
//!   bytes, only the keys and a size reckoned from the triangles.

use super::inputs_key::InputsKey;
use super::kept_bytes::KeptBytes;
use graphics_layer_metal::fast_hash::{Map as HashMap, Set as HashSet};
use std::sync::OnceLock;

/// Whether the run counts. Never in the tests of the builds, which make their own count where they want one.
pub(super) fn is_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| !cfg!(test) && std::env::var("GRAPHICS_LAYER_RAYS_COUNT_REPEATS").is_ok_and(|said| said == "1"))
}

/// The bytes of a kept bottom level for each of its triangles, for the caches that hold no bytes. Measured,
/// not known for the game's meshes: 47.3 to 49.1 on the M6 for meshes of 512 to 131,072 triangles in three
/// geometries (`local/tools/work/rays-kept/kept-in-place.m`, 31 Dec); 42 for one geometry (25 Dec).
pub(super) const KEPT_BYTES_A_TRIANGLE: u64 = 48;
/// The sizes of the caches that are reckoned beside the count, in MiB: a choice, to see where more memory
/// stops serving more. The largest is what a Mac of 32 GB has free beside the game.
pub(super) const CACHES_MIB: [u64; 3] = [512, 2048, 10240];

/// Bottom levels and the triangles they were built of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Built {
    pub bottom_levels: u64,
    pub triangles: u64,
}

impl Built {
    fn one_more(&mut self, triangle_count: u64) {
        self.bottom_levels += 1;
        self.triangles += triangle_count;
    }

    fn since(self, before: Self) -> Self {
        Self {
            bottom_levels: self.bottom_levels - before.bottom_levels,
            triangles: self.triangles - before.triangles,
        }
    }

    fn and(self, more: Self) -> Self {
        Self {
            bottom_levels: self.bottom_levels + more.bottom_levels,
            triangles: self.triangles + more.triangles,
        }
    }
}

/// One bottom level that was built, as the count wants it.
#[derive(Clone, Copy, Debug)]
pub(super) struct BuiltNow {
    /// The game's address, the number of the name that stood there before the build (0: none), and of the
    /// name the build gave.
    pub target: u64,
    pub stood_as: u64,
    pub named_as: u64,
    pub may_be_refitted: bool,
    pub triangle_count: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RepeatCounts {
    /// Those with a key, and of them those whose key was seen before: never refitted, then may be refitted.
    pub keyed: [Built; 2],
    pub seen_before: [Built; 2],
    /// Of the never refitted: what the game loaded ready-made.
    pub loaded_keyed: Built,
    pub loaded_seen_before: Built,
    /// Of those seen before (never refitted): built where a bottom level of the same key still stood.
    pub where_the_same_stood: Built,
    /// Of those seen before (never refitted): what a cache of each size of `CACHES_MIB` still held.
    pub served_by_a_cache: [Built; CACHES_MIB.len()],
}

pub struct Repeats {
    seen: HashSet<InputsKey>,
    /// By the game's address: the key of the last bottom level built there and the number of its name.
    standing: HashMap<u64, (InputsKey, u64)>,
    caches: [KeptBytes<InputsKey, ()>; CACHES_MIB.len()],
    counts: RepeatCounts,
}

impl Default for Repeats {
    fn default() -> Self {
        Self {
            seen: HashSet::default(),
            standing: HashMap::default(),
            caches: CACHES_MIB.map(|mib| KeptBytes::new(mib << 20)),
            counts: RepeatCounts::default(),
        }
    }
}

impl Repeats {
    pub fn counts(&self) -> RepeatCounts {
        self.counts
    }

    /// A bottom level of the inputs under `key` was built.
    pub(super) fn a_bottom_level_is_built(&mut self, key: InputsKey, built: BuiltNow) {
        let class = usize::from(built.may_be_refitted);
        let triangles = built.triangle_count;
        self.counts.keyed[class].one_more(triangles);
        let seen_before = !self.seen.insert(key);
        if seen_before {
            self.counts.seen_before[class].one_more(triangles);
        }
        let stood = self.standing.insert(built.target, (key, built.named_as));
        if built.may_be_refitted {
            return;
        }
        if seen_before && built.stood_as != 0 && stood == Some((key, built.stood_as)) {
            self.counts.where_the_same_stood.one_more(triangles);
        }
        for (cache, served) in self.caches.iter_mut().zip(&mut self.counts.served_by_a_cache) {
            if cache.used(&key).is_some() {
                served.one_more(triangles);
            } else {
                // Larger than the whole cache: not kept, which the cache says by itself.
                let _ = cache.keep(key, (), triangles * KEPT_BYTES_A_TRIANGLE);
            }
        }
    }

    /// The never refitted with a key and those of them seen before, so far.
    pub(super) fn never_refitted(&self) -> (Built, Built) {
        (self.counts.keyed[0], self.counts.seen_before[0])
    }

    /// Everything counted since `before` (`never_refitted`) was loaded ready-made by the game.
    pub(super) fn the_game_loaded_what_came_since(&mut self, before: (Built, Built)) {
        let (keyed, seen_before) = self.never_refitted();
        self.counts.loaded_keyed = self.counts.loaded_keyed.and(keyed.since(before.0));
        self.counts.loaded_seen_before = self.counts.loaded_seen_before.and(seen_before.since(before.1));
    }

    /// The rows of the layer's report.
    pub fn in_words(&self) -> Vec<(&'static str, u64)> {
        let counts = &self.counts;
        let mut rows = Vec::new();
        let mut both = |name: &str, built: Built| {
            rows.push((
                crate::report::count_name_kept_once(format!("repeats: bottom levels {name}")),
                built.bottom_levels,
            ));
            rows.push((
                crate::report::count_name_kept_once(format!("repeats: triangles of bottom levels {name}")),
                built.triangles,
            ));
        };
        both("never refitted, built with a key", counts.keyed[0]);
        both("never refitted, of inputs seen before in this run", counts.seen_before[0]);
        both(
            "never refitted and loaded ready-made by the game, built with a key",
            counts.loaded_keyed,
        );
        both(
            "never refitted and loaded ready-made by the game, of inputs seen before",
            counts.loaded_seen_before,
        );
        both(
            "of inputs seen before, built where the same still stood",
            counts.where_the_same_stood,
        );
        for (mib, served) in CACHES_MIB.iter().zip(counts.served_by_a_cache) {
            both(&format!("of inputs seen before that a cache of {mib} MiB still held"), served);
        }
        both(
            "that may be refitted, built with a key (the key may be of old vertices)",
            counts.keyed[1],
        );
        both(
            "that may be refitted, of inputs seen before (the key may be of old vertices)",
            counts.seen_before[1],
        );
        rows.push(("repeats: different keys seen", self.seen.len() as u64));
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn built(target: u64, stood_as: u64, named_as: u64, triangle_count: u64) -> BuiltNow {
        BuiltNow {
            target,
            stood_as,
            named_as,
            may_be_refitted: false,
            triangle_count,
        }
    }

    const ONE: Built = Built {
        bottom_levels: 1,
        triangles: 100,
    };

    #[test]
    fn a_key_counts_as_seen_before_from_its_second_build_on() {
        let mut repeats = Repeats::default();
        let (mesh, other) = (InputsKey(1, 2), InputsKey(1, 3));
        repeats.a_bottom_level_is_built(mesh, built(0x7000, 0, 1, 100));
        repeats.a_bottom_level_is_built(other, built(0x7100, 0, 2, 50));
        assert_eq!(repeats.counts().seen_before, [Built::default(); 2]);
        // Streamed out and in again at another address.
        repeats.a_bottom_level_is_built(mesh, built(0x7200, 0, 3, 100));
        let counts = repeats.counts();
        assert_eq!(
            counts.keyed[0],
            Built {
                bottom_levels: 3,
                triangles: 250
            }
        );
        assert_eq!(counts.seen_before, [ONE, Built::default()]);
        assert_eq!(counts.served_by_a_cache, [ONE; CACHES_MIB.len()]);
        assert_eq!(counts.where_the_same_stood, Built::default());
        assert!(repeats.in_words().contains(&("repeats: different keys seen", 2)));
    }

    #[test]
    fn a_bottom_level_that_may_be_refitted_is_counted_apart_and_enters_no_cache() {
        let mut repeats = Repeats::default();
        let moving = BuiltNow {
            may_be_refitted: true,
            ..built(0x7000, 0, 1, 100)
        };
        repeats.a_bottom_level_is_built(InputsKey(5, 5), moving);
        repeats.a_bottom_level_is_built(
            InputsKey(5, 5),
            BuiltNow {
                stood_as: 1,
                named_as: 2,
                ..moving
            },
        );
        let counts = repeats.counts();
        assert_eq!((counts.keyed[0], counts.seen_before), (Built::default(), [Built::default(), ONE]));
        assert_eq!(counts.served_by_a_cache, [Built::default(); CACHES_MIB.len()]);
        assert_eq!(counts.where_the_same_stood, Built::default());
    }

    #[test]
    fn a_build_where_the_same_key_still_stands_is_named_and_one_where_something_else_stood_since_is_not() {
        let mut repeats = Repeats::default();
        let mesh = InputsKey(9, 9);
        repeats.a_bottom_level_is_built(mesh, built(0x7000, 0, 1, 100));
        // The name it gave still stands there.
        repeats.a_bottom_level_is_built(mesh, built(0x7000, 1, 2, 100));
        assert_eq!(repeats.counts().where_the_same_stood, ONE);
        // Something the count did not see was named there since (a copy): name 5, not 2.
        repeats.a_bottom_level_is_built(mesh, built(0x7000, 5, 6, 100));
        // And nothing stood there at all.
        repeats.a_bottom_level_is_built(mesh, built(0x7000, 0, 7, 100));
        assert_eq!(repeats.counts().where_the_same_stood, ONE);
        assert_eq!(repeats.counts().seen_before[0].bottom_levels, 3);
    }

    #[test]
    fn a_small_cache_serves_only_what_was_used_lately() {
        let mut repeats = Repeats::default();
        // Each of these fills a third of the smallest cache.
        let large = (CACHES_MIB[0] << 20) / KEPT_BYTES_A_TRIANGLE / 3;
        for key in 0..4 {
            repeats.a_bottom_level_is_built(InputsKey(key, 0), built(0x7000 + key, 0, key + 1, large));
        }
        // The first went from the smallest cache when the fourth came; the larger ones hold all four.
        repeats.a_bottom_level_is_built(InputsKey(0, 0), built(0x9000, 0, 9, large));
        let served: Vec<u64> = repeats
            .counts()
            .served_by_a_cache
            .iter()
            .map(|served| served.bottom_levels)
            .collect();
        assert_eq!(served, [0, 1, 1]);
        assert_eq!(repeats.counts().seen_before[0].bottom_levels, 1);
    }

    #[test]
    fn what_the_game_loaded_ready_made_is_counted_from_a_mark() {
        let mut repeats = Repeats::default();
        let mesh = InputsKey(4, 4);
        repeats.a_bottom_level_is_built(mesh, built(0x7000, 0, 1, 100));
        let before = repeats.never_refitted();
        repeats.a_bottom_level_is_built(mesh, built(0x7100, 0, 2, 100));
        repeats.the_game_loaded_what_came_since(before);
        let counts = repeats.counts();
        assert_eq!((counts.loaded_keyed, counts.loaded_seen_before), (ONE, ONE));
        let rows = repeats.in_words();
        assert_eq!(rows.len(), 2 * (7 + CACHES_MIB.len()) + 1);
        assert!(rows.contains(&("repeats: triangles of bottom levels never refitted, built with a key", 200)));
    }
}
