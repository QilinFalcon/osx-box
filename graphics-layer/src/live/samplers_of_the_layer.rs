//! The samplers of the layer, heard at `sampler_make` (the name of sga's function that has the
//! sampler of a description made at an index of its table of samplers).
//!
//! The seam hears every sampler of the table as the game describes it: the description is
//! read, the game's own function goes on, and the description is translated and counted. The
//! layer's book (`graphics_layer_metal::samplers_of_the_layer`) holds the sampler at the same index of
//! a heap of the layer's own, and makes a table for the fixed samplers of every stage the
//! layer stages. The layer's lists read that heap and those tables.
//!
//! Nothing makes a sampler before a thread of the title runs, and the seams are in before
//! any does: the seam hears every one, also the ones the game makes again.
use super::answering::LocatedGame;
use super::host::SamplersOfTheHost;
use crate::pass::argument_bytes::SamplersForLists;
use crate::report::{StageReport, count_name_kept_once};
use crate::resources::places::PlacesError;
use crate::resources::sampler::{SamplerOfSga, SamplerPlaces, read_sampler};
use crate::takeover::Seam;
use crate::translation::samplers::{SamplerRefused, of_program_words, of_sga};
use graphics_layer_metal::GpuAddress;
use graphics_layer_metal::arguments::FixedSampler;
use graphics_layer_metal::sampler::{MinMagFilter, SamplerDescription, SamplerStatus};
use graphics_layer_metal::samplers_of_the_layer::{NotMade, NotNamed, SamplersOfTheLayer};
use graphics_layer_metal::fast_hash::{Map as HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError, RwLock};

pub const SAMPLER_MAKE: &str = "sampler_make";

/// A choice: how many entries all tables of fixed samplers have room for together. A table
/// has one entry for each fixed sampler of a stage and is shared by every stage with the
/// same samplers; 189 kept draws had 15 different fixed samplers.
const ENTRY_COUNT_OF_ALL_FIXED_TABLES: usize = 16_384;
/// How many different biases the report names.
const BIASES_NAMED: usize = 8;

/// The game's function: the description, the index in sga's table.
type SamplerMakeFunction = unsafe extern "system" fn(usize, u32);

#[derive(Debug)]
pub enum NotWatched {
    Places(PlacesError),
    /// The layer makes samplers, which takes a host that has a device.
    TheHostMakesNoSamplersForTheLayer,
    RoutedBefore,
}

struct Watched {
    places: SamplerPlaces,
    the_games_code: SamplerMakeFunction,
    host: SamplersOfTheHost,
}

/// What the game has described, by index of sga's table, and the book made from it. The
/// book is made at the first use that finds the host with a device, from everything told
/// until then.
#[derive(Default)]
struct Samplers {
    told: Vec<Option<SamplerDescription>>,
    book: Option<SamplersOfTheLayer>,
}

static WATCHED: OnceLock<Watched> = OnceLock::new();
static SAMPLERS: Mutex<Samplers> = Mutex::new(Samplers {
    told: Vec::new(),
    book: None,
});
/// The heap's address for the GPU; 0 while there is no book.
static HEAP: AtomicU64 = AtomicU64::new(0);
/// The table of every list of fixed samplers asked for so far; nothing where none was made.
static TABLES: RwLock<Option<HashMap<Vec<FixedSampler>, Option<GpuAddress>>>> = RwLock::new(None);

static TOLD: AtomicU64 = AtomicU64::new(0);
static TOLD_AGAIN: AtomicU64 = AtomicU64::new(0);
static TOLD_AGAIN_AS_BEFORE: AtomicU64 = AtomicU64::new(0);
static TOLD_PAST_THE_TABLE: AtomicU64 = AtomicU64::new(0);
static TOLD_NEAREST: AtomicU64 = AtomicU64::new(0);
static TOLD_NEAREST_WITH_ANISOTROPY: AtomicU64 = AtomicU64::new(0);
static TOLD_WITH_A_BIAS: AtomicU64 = AtomicU64::new(0);
/// How many samplers of each sort the game describes with 0 to 16 taps along the line of anisotropy.
static ANISOTROPIES: [[AtomicU64; 17]; SORT_NAMES.len()] = [const { [const { AtomicU64::new(0) }; 17] }; SORT_NAMES.len()];
static BIASES: Mutex<Vec<(u32, u64)>> = Mutex::new(Vec::new());
const SORT_NAMES: [&str; 2] = ["table samplers", "fixed samplers"];
static REFUSED: [[AtomicU64; SamplerRefused::ALL.len()]; SORT_NAMES.len()] =
    [const { [const { AtomicU64::new(0) }; SamplerRefused::ALL.len()] }; SORT_NAMES.len()];
static NO_SAMPLER: [AtomicU64; SamplerStatus::ALL.len()] = [const { AtomicU64::new(0) }; SamplerStatus::ALL.len()];
static NAMED: AtomicU64 = AtomicU64::new(0);
static PAST_THE_HEAP: AtomicU64 = AtomicU64::new(0);
static NO_ROOM_FOR_A_TABLE: AtomicU64 = AtomicU64::new(0);
static TABLES_ASKED: AtomicU64 = AtomicU64::new(0);
static TABLES_GIVEN_TO_LISTS: AtomicU64 = AtomicU64::new(0);
static BOOK_NOT_MADE: AtomicU64 = AtomicU64::new(0);
static FIRST_NOT_MADE: OnceLock<String> = OnceLock::new();

fn count(counter: &AtomicU64) {
    counter.fetch_add(1, Ordering::Relaxed);
}

fn count_not_named(not_named: NotNamed) {
    match not_named {
        NotNamed::PastTheHeap => count(&PAST_THE_HEAP),
        NotNamed::NoSampler(status) => count(&NO_SAMPLER[status as usize]),
        NotNamed::NoRoomForTheTable => count(&NO_ROOM_FOR_A_TABLE),
    }
}

impl Samplers {
    /// The book, made now if the host can and there is none.
    fn book(&mut self, host: SamplersOfTheHost) -> Option<&mut SamplersOfTheLayer> {
        if self.book.is_none() {
            let made = crate::platform::start::started()
                .map(|started| started.queue.library())
                .zip((host.programs_read_samplers)())
                .ok_or(NotMade::NoMemoryForEntries)
                .and_then(|(library, programs)| SamplersOfTheLayer::new(library, programs, ENTRY_COUNT_OF_ALL_FIXED_TABLES));
            match made {
                Ok(mut book) => {
                    let told = self.told.iter().enumerate();
                    for (index, description) in told.filter_map(|(index, told)| Some((index, (*told)?))) {
                        name(&mut book, index as u32, description);
                    }
                    HEAP.store(book.heap().0, Ordering::Release);
                    self.book = Some(book);
                }
                Err(why) => {
                    count(&BOOK_NOT_MADE);
                    FIRST_NOT_MADE.get_or_init(|| format!("{why:?}"));
                }
            }
        }
        self.book.as_mut()
    }
}

fn count_anisotropy(sort: usize, described: SamplerDescription) {
    count(&ANISOTROPIES[sort][usize::from(described.most_anisotropy)]);
}

/// A sampler of the table, as the layer makes it. Walls and the like show no more with more
/// anisotropy, and the GPU takes longer: only the ground's is raised.
fn as_wished(host: &SamplersOfTheHost, index: u32, described: SamplerDescription) -> SamplerDescription {
    if index == host.sampler_of_the_ground {
        described.with_anisotropy_of_at_least(host.least_anisotropy)
    } else {
        described
    }
}

fn name(book: &mut SamplersOfTheLayer, index: u32, description: SamplerDescription) {
    match book.name(index, description) {
        Ok(()) => count(&NAMED),
        Err(not_named) => count_not_named(not_named),
    }
}

fn count_what_sga_says(sampler: &SamplerOfSga, described: &Result<SamplerDescription, SamplerRefused>) {
    if sampler.level_bias != 0.0 {
        count(&TOLD_WITH_A_BIAS);
    }
    let mut biases = BIASES.lock().unwrap_or_else(PoisonError::into_inner);
    let bits = sampler.level_bias.to_bits();
    match biases.iter().position(|(known, _)| *known == bits) {
        Some(at) => biases[at].1 += 1,
        None if biases.len() < BIASES_NAMED => biases.push((bits, 1)),
        None => {}
    }
    drop(biases);
    match described {
        Ok(description) if description.when_minified == MinMagFilter::Nearest || description.when_magnified == MinMagFilter::Nearest => {
            count(&TOLD_NEAREST);
            if sampler.anisotropy > 1 {
                count(&TOLD_NEAREST_WITH_ANISOTROPY);
            }
        }
        Ok(_) => {}
        Err(refused) => count(&REFUSED[0][*refused as usize]),
    }
}

fn told(watched: &Watched, index: u32, sampler: &SamplerOfSga) {
    count(&TOLD);
    let ours = of_sga(sampler);
    count_what_sga_says(sampler, &ours);
    if index >= watched.places.table_entry_count {
        return count(&TOLD_PAST_THE_TABLE);
    }
    // A sampler the layer does not describe leaves the plain one at its index.
    let described = ours.unwrap_or(SamplerDescription::PLAIN);
    count_anisotropy(0, described);
    let description = as_wished(&watched.host, index, described);
    let mut samplers = SAMPLERS.lock().unwrap_or_else(PoisonError::into_inner);
    samplers.told.resize(watched.places.table_entry_count as usize, None);
    if let Some(before) = samplers.told[index as usize].replace(description) {
        count(&TOLD_AGAIN);
        if before == description {
            count(&TOLD_AGAIN_AS_BEFORE);
        }
    }
    if let Some(book) = samplers.book(watched.host) {
        name(book, index, description);
    }
}

extern "system" fn sampler_make(description: usize, index: u32) {
    let watched = WATCHED.get().expect("the seam is routed here only after this was set");
    // SAFETY: the game called its function with this description, and discovery read the
    // places from this image. Read before the call: the game's code does not change it, and
    // nothing says it stands after.
    let sampler = unsafe { read_sampler(&watched.places, description) };
    // SAFETY: the address of the game's own function, kept by the seam, called with the
    // arguments the game passed for this call.
    unsafe { (watched.the_games_code)(description, index) };
    told(watched, index, &sampler);
}

/// Routes the seam of `sampler_make` to the code above. On an error nothing is routed and
/// the game's code keeps every call.
///
/// # Safety
/// `game` must be the running game's image with its code in place, and `seam` the installed
/// seam of `sampler_make` in it.
pub unsafe fn route(game: &LocatedGame<'_>, seam: &Seam, host: Option<SamplersOfTheHost>) -> Result<(), NotWatched> {
    let host = host.ok_or(NotWatched::TheHostMakesNoSamplersForTheLayer)?;
    let watched = Watched {
        places: SamplerPlaces::from_fields(|field| game.field(field)).map_err(NotWatched::Places)?,
        // SAFETY: the seam keeps the way into the game's own function, which has this signature.
        the_games_code: unsafe { std::mem::transmute::<usize, SamplerMakeFunction>(seam.original()) },
        host,
    };
    WATCHED.set(watched).map_err(|_| NotWatched::RoutedBefore)?;
    seam.route_to(sampler_make as extern "system" fn(usize, u32) as *const () as usize);
    Ok(())
}

/// What a list of the layer stages its arguments with: nothing while the seam is not routed.
pub fn for_lists() -> Option<SamplersForLists> {
    let watched = WATCHED.get()?;
    let heap = || match HEAP.load(Ordering::Acquire) {
        0 => {
            let mut samplers = SAMPLERS.lock().unwrap_or_else(PoisonError::into_inner);
            samplers.book(watched.host).map(|book| book.heap())
        }
        heap => Some(GpuAddress(heap)),
    };
    Some(SamplersForLists {
        heap: heap(),
        table_of: table_of_fixed_samplers,
    })
}

fn table_of_fixed_samplers(fixed: &[FixedSampler]) -> Option<GpuAddress> {
    let watched = WATCHED.get()?;
    let known = TABLES
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .and_then(|tables| tables.get(fixed).copied());
    let table = match known {
        Some(table) => table,
        None => make_the_table_of(watched, fixed)?,
    };
    if table.is_some() {
        count(&TABLES_GIVEN_TO_LISTS);
    }
    table
}

/// The table of a list of fixed samplers met for the first time; nothing outside while there
/// is no book to ask, so that the list is asked again.
fn make_the_table_of(watched: &Watched, fixed: &[FixedSampler]) -> Option<Option<GpuAddress>> {
    let mut samplers = SAMPLERS.lock().unwrap_or_else(PoisonError::into_inner);
    let book = samplers.book(watched.host)?;
    count(&TABLES_ASKED);
    let described: Result<Vec<SamplerDescription>, SamplerRefused> = fixed.iter().map(of_program_words).collect();
    let table = match described {
        Ok(described) => {
            described.iter().for_each(|sampler| count_anisotropy(1, *sampler));
            book.table_of(&described).map_err(count_not_named).ok()
        }
        Err(refused) => {
            count(&REFUSED[1][refused as usize]);
            None
        }
    };
    TABLES
        .write()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_with(HashMap::default)
        .insert(fixed.to_vec(), table);
    Some(table)
}

/// Nothing while the seam is not routed.
pub fn report() -> Option<StageReport> {
    let watched = WATCHED.get()?;
    let of = |counter: &AtomicU64| counter.load(Ordering::Relaxed);
    let mut counts = vec![
        ("samplers of sga's table told", of(&TOLD)),
        ("of them, at an index told before", of(&TOLD_AGAIN)),
        ("of those, as before", of(&TOLD_AGAIN_AS_BEFORE)),
        (
            "entries sga's table has, by the game's own loop",
            u64::from(watched.places.table_entry_count),
        ),
        ("ERROR: told at an index past sga's table", of(&TOLD_PAST_THE_TABLE)),
        ("told with a nearest filter", of(&TOLD_NEAREST)),
        (
            "of them, with an anisotropy above 1 in the description",
            of(&TOLD_NEAREST_WITH_ANISOTROPY),
        ),
        ("told with a bias", of(&TOLD_WITH_A_BIAS)),
    ];
    for (bits, times) in BIASES.lock().unwrap_or_else(PoisonError::into_inner).iter() {
        let name = count_name_kept_once(format!("told with the bias {:.4}", f32::from_bits(*bits)));
        counts.push((name, *times));
    }
    counts.push(("the least anisotropy the player wants of the ground", u64::from(watched.host.least_anisotropy)));
    for (sort, sort_name) in SORT_NAMES.iter().enumerate() {
        for (taps, times) in ANISOTROPIES[sort].iter().enumerate().filter(|(_, times)| of(times) > 0) {
            counts.push((count_name_kept_once(format!("{sort_name} the game wants with anisotropy {taps}")), of(times)));
        }
        for refused in SamplerRefused::ALL {
            let name = count_name_kept_once(format!("{sort_name} not described: {}", refused.in_words()));
            counts.push((name, of(&REFUSED[sort][refused as usize])));
        }
    }
    let book = SAMPLERS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .book
        .as_ref()
        .map(|book| book.counts());
    let book = book.unwrap_or_default();
    counts.extend([
        ("entries of the layer's heap named", of(&NAMED)),
        ("ERROR: entries past the layer's heap", of(&PAST_THE_HEAP)),
        ("different samplers the layer made", book.samplers_made),
        ("lists of fixed samplers met", of(&TABLES_ASKED)),
        ("tables of fixed samplers the layer made", book.tables_made),
        ("entries of those tables", book.table_entries_used),
        ("ERROR: tables there was no room for", of(&NO_ROOM_FOR_A_TABLE)),
        ("stages that read a table of the layer's", of(&TABLES_GIVEN_TO_LISTS)),
        ("times the book could not be made (no device yet, or no memory)", of(&BOOK_NOT_MADE)),
    ]);
    for status in SamplerStatus::ALL.into_iter().filter(|status| *status != SamplerStatus::Made) {
        let name = count_name_kept_once(format!("ERROR: samplers {}", status.in_words()));
        counts.push((name, of(&NO_SAMPLER[status as usize])));
    }
    Some(StageReport {
        name: SAMPLER_MAKE.to_string(),
        counts,
        first_difference: FIRST_NOT_MADE.get().map(|why| format!("the book was not made at first: {why}")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_grounds_sampler_is_raised() {
        let host = SamplersOfTheHost { programs_read_samplers: || None, sampler_of_the_ground: 75, least_anisotropy: 16 };
        let of_four = SamplerDescription { most_anisotropy: 4, ..SamplerDescription::PLAIN };
        assert_eq!(as_wished(&host, 75, of_four).most_anisotropy, 16);
        assert_eq!(as_wished(&host, 74, of_four), of_four);
        let as_the_game_says = SamplersOfTheHost { least_anisotropy: 1, ..host };
        assert_eq!(as_wished(&as_the_game_says, 75, of_four), of_four);
    }
}
