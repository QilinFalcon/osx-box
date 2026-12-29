//! The clears of the game made by the layer: its own pass for every target a clear reaches,
//! made at the seam of the game's clear function (`CLEAR`).
//!
//! The game's clear function still runs: it opens a list where the context has none, changes
//! the states of the targets in its own books and sends what it gathered. What it asks of its
//! list for the clear itself asks nothing of the layer (`crate::platform::list_object`). A
//! target the layer can make no pass for (no clear value read, a view of several layers, a
//! texture nobody has) is not cleared, and counted by its reason.
//!
//! Where the layer's pass stands: at the point of the list's work where the game's function
//! returns. Folding the clear into the start of the layer's own next pass on the target is
//! not done here.
use super::answering::LocatedGame;
use super::clears_read::{ClearsNotRead, ClearsReader};
use crate::pass::bound::ResourceObject;
use crate::pass::clear_pass::{ClearNotMade, ClearOfATarget, clears_of_single_targets, pass_of_a_clear, targets_of_a_clear};
use crate::pass::host::ListObject;
use crate::pass::render_run::FinishedPass;
use crate::platform::place_in_a_list::PlaceInAList;
use crate::render::targets::{TargetPlaces, bound_targets};
use crate::report::StageReport;
use crate::resources::clear::{AskedClear, ClearedTargets, cleared_targets};
use crate::resources::resource::{ResourcePlaces, read_resource};
use crate::resources::texture::{TexturePlaces, read_texture};
use crate::resources::tracking::{ClearValue, TrackingPlaces, clear_value, record_of};
use crate::sga::ContextKind;
use crate::takeover::Seam;
use graphics_layer_metal::render_pass::PassTargets;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

/// The seam of the game's clear function.
pub const CLEAR: &str = "clear";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotMade {
    NotRead(ClearsNotRead),
    /// A place of the game's the seam reads by is not known, as text.
    Places(String),
    RoutedBefore,
}

struct ClearsMadeByTheLayer {
    lists: &'static dyn PlaceInAList,
    reader: ClearsReader,
    made: AtomicU64,
    not_made: [AtomicU64; ClearNotMade::COUNT_NAMES.len()],
    /// The game's function left the context without a list: nothing of the call was made.
    no_list_after_the_games_clear: AtomicU64,
}

impl ClearsMadeByTheLayer {
    fn new(kind: ContextKind, game: &LocatedGame<'_>, lists: &'static dyn PlaceInAList) -> Result<Self, NotMade> {
        Ok(Self {
            lists,
            reader: ClearsReader::new(kind, game).map_err(NotMade::NotRead)?,
            made: AtomicU64::new(0),
            not_made: Default::default(),
            no_list_after_the_games_clear: AtomicU64::new(0),
        })
    }

    /// Runs the game's clear of `cleared` for `context` and makes every clear of it the layer
    /// has a pass for. `value_of` is the clear value of a resource.
    ///
    /// # Safety
    /// On the thread that records into `context`, a live context of the kind this was made
    /// for, with the targets of `cleared` bound, which `the_games_clear` leaves bound.
    unsafe fn around_the_games_clear<Answer>(
        &self,
        context: usize,
        cleared: &ClearedTargets,
        value_of: impl Fn(ResourceObject) -> Option<ClearValue>,
        the_games_clear: impl FnOnce() -> Answer,
    ) -> Answer {
        let mut passes: Vec<(PassTargets, FinishedPass)> = Vec::new();
        for clear in &clears_of_single_targets(cleared) {
            // SAFETY: the caller's: the target is bound by a live context.
            match unsafe { self.pass_of(clear, value_of(clear.target.resource)) } {
                Ok(pass) => passes.push(pass),
                Err(why) => {
                    self.not_made[why.count_index()].fetch_add(1, Ordering::Relaxed);
                }
            }
        }
        let answer = the_games_clear();
        // SAFETY: the caller's live context. The game's clear has opened a list where there was none.
        let Some(list) = (unsafe { self.reader.list_of(context) }) else {
            self.no_list_after_the_games_clear.fetch_add(1, Ordering::Relaxed);
            return answer;
        };
        self.put(list, passes);
        answer
    }

    /// A pass without a draw stages nothing and reads no memory of the game. The passes wait
    /// for what the list goes on with (`super::clears_that_wait`).
    fn put(&self, list: ListObject, passes: Vec<(PassTargets, FinishedPass)>) {
        if passes.is_empty() {
            return;
        }
        super::compute_pass::put_in_what_this_thread_holds_for(list);
        for (targets, pass) in passes {
            super::clears_that_wait::hold(self.lists, list, targets, pass.list);
            self.made.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// # Safety
    /// As `ClearsReader::texture_of`.
    unsafe fn pass_of(&self, clear: &ClearOfATarget, value: Option<ClearValue>) -> Result<(PassTargets, FinishedPass), ClearNotMade> {
        // SAFETY: the caller's.
        let read = unsafe { self.reader.texture_of(clear, value) };
        targets_of_a_clear(clear, read).and_then(|targets| pass_of_a_clear(&targets))
    }

    fn report(&self) -> StageReport {
        let load = |count: &AtomicU64| count.load(Ordering::Relaxed);
        let mut counts = vec![("clears of single targets made by the layer", load(&self.made))];
        counts.extend(super::clears_that_wait::counts());
        counts.extend(ClearNotMade::COUNT_NAMES.into_iter().zip(self.not_made.iter().map(load)));
        counts.push((
            "NOT MADE: the game's function left the context without a list",
            load(&self.no_list_after_the_games_clear),
        ));
        StageReport {
            name: "clear_made_by_the_layer".to_string(),
            counts,
            first_difference: None,
        }
    }
}

/// The game's clear: context, the colour slots, "clear depth", "clear stencil".
type ClearFunction = unsafe extern "system" fn(usize, usize, usize, usize) -> usize;

struct RoutedClear {
    image_base: usize,
    targets: TargetPlaces,
    textures: TexturePlaces,
    resources: ResourcePlaces,
    tracking: TrackingPlaces,
    made: ClearsMadeByTheLayer,
    /// The targets a clear reaches could not be read: the game's function ran, nothing was made.
    targets_not_read: AtomicU64,
    the_games_code: ClearFunction,
}

static ROUTED_CLEAR: OnceLock<RoutedClear> = OnceLock::new();

/// WRITTEN DOWN, NOT DERIVED: the game's clear takes "clear depth" and "clear stencil" as bytes.
fn is_asked(flag: usize) -> bool {
    flag.to_le_bytes()[0] != 0
}

impl RoutedClear {
    /// # Safety
    /// `resource` must be a live resource of sga, read while nothing remakes it.
    unsafe fn clear_value(&self, resource: ResourceObject) -> Option<ClearValue> {
        // SAFETY: the caller's resource and its own record; the image is the mapped game the
        // places were read from.
        unsafe {
            let facts = read_resource(&self.resources, resource);
            let record = record_of(&self.tracking, self.image_base, facts.tracking_number?)?;
            clear_value(&self.tracking, record, facts.usage)
        }
    }
}

extern "system" fn clear(context: usize, colour_slots: usize, depth: usize, stencil: usize) -> usize {
    let routed = ROUTED_CLEAR.get().expect("the seam is routed here only after this was set");
    // SAFETY: the game's own function, kept by the seam, with what the game passed.
    let the_games_code = || unsafe { (routed.the_games_code)(context, colour_slots, depth, stencil) };
    let asked = AskedClear {
        colour_slots: colour_slots as u32,
        depth: is_asked(depth),
        stencil: is_asked(stencil),
    };
    // SAFETY: the game clears on the thread that records into this graphics context, so the
    // bound targets and their resources stand still and live; discovery read the places from
    // this image.
    let cleared = unsafe {
        bound_targets(&routed.targets, context)
            .ok()
            .map(|bound| cleared_targets(asked, &bound, |resource| read_texture(&routed.textures, resource).has_stencil_plane))
    };
    let Some(cleared) = cleared else {
        routed.targets_not_read.fetch_add(1, Ordering::Relaxed);
        return the_games_code();
    };
    // SAFETY: on the thread that records into this context; the game's clear changes no
    // target bound.
    unsafe {
        routed
            .made
            .around_the_games_clear(context, &cleared, |resource| routed.clear_value(resource), the_games_code)
    }
}

/// Routes the seam of the game's clear function. On an error nothing is routed and the game's
/// code keeps every call.
///
/// # Safety
/// `game` must be the running game's image with its code in place, and `seam` the installed
/// seam of `CLEAR` in it.
pub unsafe fn route(kind: ContextKind, game: &LocatedGame<'_>, seam: &Seam, lists: &'static dyn PlaceInAList) -> Result<(), NotMade> {
    fn places<Error: std::fmt::Debug>(error: Error) -> NotMade {
        NotMade::Places(format!("{error:?}"))
    }
    let field = |name: &'static str| game.field(name);
    let routed = RoutedClear {
        image_base: game.base,
        targets: TargetPlaces::from_fields(field).map_err(places)?,
        textures: TexturePlaces::from_fields(field).map_err(places)?,
        resources: ResourcePlaces::from_fields(field).map_err(places)?,
        tracking: TrackingPlaces::from_fields(field).map_err(places)?,
        made: ClearsMadeByTheLayer::new(kind, game, lists)?,
        targets_not_read: AtomicU64::new(0),
        // SAFETY: the seam keeps the way into the game's own function, which takes the context,
        // the colour slots and two flags.
        the_games_code: unsafe { std::mem::transmute::<usize, ClearFunction>(seam.original()) },
    };
    ROUTED_CLEAR.set(routed).map_err(|_| NotMade::RoutedBefore)?;
    seam.route_to(clear as extern "system" fn(usize, usize, usize, usize) -> usize as *const () as usize);
    Ok(())
}

/// What the layer has made of the game's clears so far.
pub fn report() -> Option<StageReport> {
    let routed = ROUTED_CLEAR.get()?;
    let mut report = routed.made.report();
    report.counts.push((
        "NOT MADE: the targets of a clear could not be read",
        routed.targets_not_read.load(Ordering::Relaxed),
    ));
    Some(report)
}
