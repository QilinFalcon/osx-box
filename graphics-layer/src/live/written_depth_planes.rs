//! The views programs write on a plane of a depth texture, kept by the record of each: what
//! the game said where it made the view, and the texture of numbers the layer gives it
//! (`translation::written_depth_planes` has the rule and the copies).
//!
//! - **Told by the game's maker of written views** (`written_view_make`, known by its shape;
//!   the one maker of such views in the build read). After the game's own function has made
//!   the view, its record is the key: the address the heap of views knows a slot's content
//!   by. A view made again, or another view made where a record stood, takes the place of
//!   what was kept there.
//! - **The heap of views shows the texture of numbers at the view's record.** The book is an
//!   owner of textures there (`super::textures_in_the_heap`): while the game's maker runs
//!   for a view on a plane of depth, the record the heap hears being made on that thread is
//!   this owner's, and the slot and every copy a fill makes of it show what the owner says:
//!   nothing until the texture is made, the texture from then on, nothing again before it
//!   is let go. That the one record made meanwhile is the view's own is held against the
//!   view after the call and counted where it is not so.
//! - **The texture of numbers is made at the first dispatch** that has the view in its
//!   tables, not with the view: most such views are never written (317 made and 24 written
//!   in a drive, `docs/textures/texture-memory.md`).
//! - **It goes with the view**: where the view is made again, and where the game gives the
//!   depth texture back. A list recorded by then reads its slot when it runs: so the texture
//!   waits until every such list has run (`commits_may_have_run`), is then taken out of the
//!   slots that still show it, and is the maker's to let go when no list names it. A view
//!   made at the same record meanwhile shows the texture of the view before until then, or
//!   its own once a dispatch made one, which the late hiding leaves alone.
//! - **A dispatch** asks for the planes of the written views in its tables: the views in
//!   the context's slots for a table made from a layout, and what the slots of a table
//!   other code prepared show (`planes_of_a_dispatch`, asked by `compute_pass`), and
//!   records the copies around itself (`copies_in`, `copies_back`). A dispatch that is
//!   refused its planes is not recorded.
//!
//! NOT COVERED, counted nowhere: a draw whose program writes such a view. Its slot shows the
//! texture of numbers, or nothing while none is made, and the plane is not copied.
//!
//! - **The copy in front is left out where it would change nothing**: the texture of numbers
//!   held the plane once, and since then only dispatches through it wrote the depth texture.
//!   Lists are recorded on several threads and run in another order, so there is no asking
//!   "since when": a depth texture that was ever a target of a pass, a clear or a copy
//!   (`others_may_write`), or that has two textures of numbers, is copied in front for good.
//!   The first such pass may run in front of a dispatch recorded before it: once in the life
//!   of a texture, that dispatch does not see what the pass drew.
//! - **The copy behind is left out where nothing reads the plane**: `DISPATCHES_UNREAD`
//!   dispatches in a row went into the one texture of numbers of the depth texture, and in all
//!   that time no pass, clear or copy named the depth texture and no table held a view of it.
//!   The first that does ends it for good: every later dispatch copies back. That first
//!   reader itself finds the plane as it was last copied, once in the life of a texture.
//!   What the game has for its full-size depth (`CS_DepthUpscale`): its read view and its
//!   target view are bound as depth targets only, by passes that seldom run.
//!
//! Nothing here knows a program.
use super::answering::LocatedGame;
use crate::memory::waiting::Waiting;
use crate::pass::bound::ResourceObject;
use crate::platform::start::started;
use crate::report::{StageReport, count_name_kept_once};
use crate::resources::places::PlacesError;
use crate::resources::texture::{TextureFacts, TexturePlaces, read_texture};
use crate::resources::written_view::{Plane, WrittenViewPlaces, read_description, record_of_the_view};
use crate::submission::lists_of_the_game::Moment;
use crate::takeover::Seam;
use crate::translation::written_depth_planes::{NotNumbers, PlaneAndNumbers, PlaneWritten, plane_written, texture_of_numbers};
use graphics_layer_metal::heap::HeapEntry;
use graphics_layer_metal::render_pass::TextureHandle;
use graphics_layer_metal::target_texture::TargetTextureDescription;
use std::cell::RefCell;
use std::collections::BTreeMap;
use graphics_layer_metal::fast_hash::{Map as HashMap, Set as HashSet};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

/// The seam of the game's maker of written views.
pub const WRITTEN_VIEW_MAKE: &str = "written_view_make";

/// The name the book has as an owner of textures in the heap of views.
pub const OWNER: &str = "the written planes of depth";

/// So many dispatches in a row into a plane nothing reads, before the copy behind is left out.
/// A choice: two seconds of a plane written each frame, never reached by a shadow map that is
/// filled now and then.
const DISPATCHES_UNREAD: u32 = 120;

/// A texture of numbers, and the id an entry of a heap of views names it by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NumbersMade {
    pub texture: TextureHandle,
    pub id_in_a_heap: u64,
}

/// Who makes the textures of numbers: the layer's own device.
pub trait MakesTexturesOfNumbers: Sync {
    /// Nothing where the device gave none.
    fn texture(&self, description: TargetTextureDescription) -> Option<NumbersMade>;
    /// How many let go still wait for their lists.
    fn waiting_to_go(&self) -> u64;
    /// The texture is let go when no list recorded or submitted names it any more: never
    /// while one can read or write it.
    fn let_go_when_no_list_names_it(&self, texture: TextureHandle);
}

/// Why a dispatch does not get the planes of its written views.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaneNotCopied {
    /// The record is no written view on a plane of depth the book keeps.
    NoPlaneAtTheRecord(u64),
    /// Its texture of numbers could not be made (counted by reason).
    NoNumbers(u64),
    /// The depth texture the plane is of is no texture of the layer's.
    TheDepthTextureIsNotTheLayers(u64),
}

type FourWordFunction = unsafe extern "system" fn(usize, usize, usize, usize) -> usize;

#[derive(Clone, Copy, Debug)]
struct Places {
    textures: TexturePlaces,
    written: WrittenViewPlaces,
}

impl Places {
    fn of(game: &LocatedGame<'_>) -> Result<Self, PlacesError> {
        Ok(Self {
            textures: TexturePlaces::from_fields(|field| game.field(field))?,
            written: WrittenViewPlaces::from_fields(|field| game.field(field))?,
        })
    }
}

/// A texture of numbers whose view is gone, with the record the heap of views knew it by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Gone {
    record: u64,
    numbers: NumbersMade,
}

/// What the book keeps for one record.
#[derive(Clone, Copy, Debug)]
struct Kept {
    view: usize,
    depth_texture: usize,
    facts: TextureFacts,
    written: PlaneWritten,
    numbers: Option<(NumbersMade, [u32; 2])>,
    /// A dispatch was given the numbers with the plane copied into them.
    held_the_plane: bool,
    /// Dispatches since the numbers were made at which nothing was seen to read the plane.
    dispatches_unread: u32,
    /// The last dispatch was not copied back: the plane is older than the numbers.
    the_plane_is_behind: bool,
}

#[derive(Default)]
struct Book {
    by_record: HashMap<u64, Kept>,
    record_of_the_view: HashMap<usize, u64>,
    /// Depth textures something else than a dispatch through their one texture of numbers may write.
    written_by_others: HashSet<usize>,
    /// Depth textures a table was seen to hold a view of.
    read_by_programs: HashSet<usize>,
    /// Textures whose view is gone, which lists recorded by then may still read.
    going: Waiting<Gone>,
    counts: BTreeMap<&'static str, u64>,
}

impl Book {
    fn count(&mut self, name: &'static str) {
        *self.counts.entry(name).or_default() += 1;
    }

    /// What was kept at `record` goes; its texture of numbers, if one was made.
    fn forget(&mut self, record: u64) -> Option<Gone> {
        let kept = self.by_record.remove(&record)?;
        self.record_of_the_view.remove(&kept.view);
        kept.numbers.map(|(numbers, _)| Gone { record, numbers })
    }

    /// The game made a written view `view` with its record at `record`; `plane` where it is
    /// on a plane of depth. What stood for the view or at the record before goes.
    fn made(&mut self, view: usize, record: u64, plane: Option<(usize, TextureFacts, PlaneWritten)>) -> Vec<Gone> {
        let record_before = self.record_of_the_view.get(&view).copied();
        let gone: Vec<Gone> = [record_before, Some(record)]
            .into_iter()
            .flatten()
            .filter_map(|record| self.forget(record))
            .collect();
        if let Some((depth_texture, facts, written)) = plane {
            self.record_of_the_view.insert(view, record);
            self.by_record.insert(
                record,
                Kept {
                    view,
                    depth_texture,
                    facts,
                    written,
                    numbers: None,
                    held_the_plane: false,
                    dispatches_unread: 0,
                    the_plane_is_behind: false,
                },
            );
            self.count(count_name_kept_once(format!(
                "made: a written view on the {} of a depth texture of format {}, as numbers of format {}",
                match written.plane {
                    Plane::Depth => "depth plane",
                    Plane::Stencil => "stencil plane",
                },
                facts.format.0,
                written.numbers.0
            )));
        }
        gone
    }

    fn given_back(&mut self, depth_texture: usize) -> Vec<Gone> {
        self.written_by_others.remove(&depth_texture);
        self.read_by_programs.remove(&depth_texture);
        let records: Vec<u64> = self
            .by_record
            .iter()
            .filter(|(_, kept)| kept.depth_texture == depth_texture)
            .map(|(record, _)| *record)
            .collect();
        records.into_iter().filter_map(|record| self.forget(record)).collect()
    }
}

struct Planes {
    places: Places,
    maker: &'static dyn MakesTexturesOfNumbers,
    /// Says to the heap of views what the slots of a record show from now on.
    the_heap_shows: fn(record: u64, entry: HeapEntry),
    /// Says to the heap of views that the texture of that id goes: the slots of the record
    /// that still show it show nothing.
    the_heap_shows_no_longer: fn(record: u64, texture_id: u64),
    /// Whether a table holds a view of the game's depth texture.
    a_table_holds_a_view_of: fn(depth_texture: usize) -> bool,
    the_games_maker: OnceLock<FourWordFunction>,
    book: Mutex<Book>,
}

impl Planes {
    fn book(&self) -> MutexGuard<'_, Book> {
        self.book.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The views of these textures went at `at`: they wait for the lists recorded by then.
    fn let_go(&self, gone: Vec<Gone>, at: Moment) {
        let mut book = self.book();
        for gone in gone {
            book.going.wait(at, gone);
        }
    }

    /// Every list recorded up to `run` has run: no slot shows a texture whose view went by
    /// then any more, and it is the maker's to let go.
    fn lists_have_run(&self, run: Moment) {
        let due: Vec<Gone> = self.book().going.free(run).collect();
        for Gone { record, numbers } in due {
            (self.the_heap_shows_no_longer)(record, numbers.id_in_a_heap);
            self.maker.let_go_when_no_list_names_it(numbers.texture);
        }
    }

    fn plane_of_the_record(&self, record: u64) -> Option<PlaneWritten> {
        self.book().by_record.get(&record).map(|kept| kept.written)
    }

    /// The texture of numbers of the view at `record`, made now if it was not. Nothing where
    /// the record is no such view or none could be made, counted by reason.
    fn numbers_made_for(&self, record: u64) -> Option<TextureHandle> {
        let mut book = self.book();
        let kept = *book.by_record.get(&record)?;
        if let Some((numbers, _)) = kept.numbers {
            return Some(numbers.texture);
        }
        let description = match texture_of_numbers(&kept.written, &kept.facts) {
            Ok(description) => description,
            Err(why) => {
                book.count(match why {
                    NotNumbers::KindOfTexture(_) => "NO NUMBERS: the depth texture is not of rows and columns",
                    NotNumbers::Multisampled(_) => "NO NUMBERS: the depth texture has more than one sample a texel",
                    NotNumbers::PartsOutsideTheTexture => "NO NUMBERS: the view's mip or layers lie outside the texture",
                    NotNumbers::Format(_) => "NO NUMBERS: the format of numbers has no line Metal lets programs write",
                });
                return None;
            }
        };
        // Made under the book's lock: two dispatches of one record make one texture. An id 0
        // is never shown in a slot, so a texture without an id is no texture.
        let Some(made) = self.maker.texture(description).filter(|made| made.id_in_a_heap != 0) else {
            book.count("NO NUMBERS: the device gave no texture");
            return None;
        };
        book.count("textures of numbers made at a first dispatch");
        if book
            .by_record
            .values()
            .any(|other| other.depth_texture == kept.depth_texture && other.numbers.is_some())
        {
            book.written_by_others.insert(kept.depth_texture);
        }
        if let Some(kept) = book.by_record.get_mut(&record) {
            kept.numbers = Some((made, [description.width, description.height]));
        }
        drop(book);
        // The entry of a whole texture: no address, read from its first level.
        let entry = HeapEntry {
            address: 0,
            texture_id: made.id_in_a_heap,
            metadata: 0,
        };
        (self.the_heap_shows)(record, entry);
        Some(made.texture)
    }

    fn planes_of_a_dispatch(
        &self,
        records: &[u64],
        texture_of_the_plane: &dyn Fn(ResourceObject, Plane) -> Option<TextureHandle>,
    ) -> Result<Vec<PlaneAndNumbers>, PlaneNotCopied> {
        for record in records {
            self.numbers_made_for(*record);
        }
        // Asked without the book held: the heap has locks of its own.
        let depth_textures: HashSet<usize> = {
            let book = self.book();
            records
                .iter()
                .filter_map(|record| Some(book.by_record.get(record)?.depth_texture))
                .collect()
        };
        let read: Vec<usize> = depth_textures
            .into_iter()
            .filter(|texture| (self.a_table_holds_a_view_of)(*texture))
            .collect();
        let mut book = self.book();
        book.read_by_programs.extend(read);
        let mut planes: Vec<PlaneAndNumbers> = Vec::with_capacity(records.len());
        for record in records {
            let kept = book.by_record.get(record).ok_or(PlaneNotCopied::NoPlaneAtTheRecord(*record))?;
            let (numbers, size) = kept.numbers.ok_or(PlaneNotCopied::NoNumbers(*record))?;
            let plane_texture = texture_of_the_plane(ResourceObject(kept.depth_texture), kept.written.plane)
                .ok_or(PlaneNotCopied::TheDepthTextureIsNotTheLayers(*record))?;
            // A record in two tables of one dispatch is one plane.
            if planes.iter().all(|plane| plane.numbers != numbers.texture) {
                let named_by_others = book.written_by_others.contains(&kept.depth_texture);
                let nobody_reads_the_plane = kept.held_the_plane
                    && !named_by_others
                    && !book.read_by_programs.contains(&kept.depth_texture)
                    && kept.dispatches_unread >= DISPATCHES_UNREAD;
                planes.push(PlaneAndNumbers {
                    written: kept.written,
                    plane_texture,
                    numbers: numbers.texture,
                    size,
                    // A plane that is behind its numbers is never copied over them.
                    numbers_hold_the_plane: kept.held_the_plane && (!named_by_others || kept.the_plane_is_behind),
                    nobody_reads_the_plane,
                });
            }
        }
        for record in records {
            if let Some(kept) = book.by_record.get_mut(record) {
                kept.held_the_plane = true;
                kept.dispatches_unread = kept.dispatches_unread.saturating_add(1);
                kept.the_plane_is_behind = planes
                    .iter()
                    .any(|plane| plane.nobody_reads_the_plane && kept.numbers.is_some_and(|(numbers, _)| numbers.texture == plane.numbers));
            }
        }
        if planes.iter().any(|plane| plane.nobody_reads_the_plane) {
            book.count("dispatches into a plane nothing reads: not copied back");
        }
        if planes.iter().any(|plane| plane.numbers_hold_the_plane) {
            book.count("dispatches whose numbers held a plane: not copied in front");
        }
        Ok(planes)
    }

    fn report(&self) -> StageReport {
        let book = self.book();
        let with_numbers = book.by_record.values().filter(|kept| kept.numbers.is_some()).count();
        StageReport {
            name: WRITTEN_VIEW_MAKE.to_string(),
            counts: book
                .counts
                .iter()
                .map(|(name, count)| (*name, *count))
                .chain([
                    (
                        "textures of numbers let go that wait for their lists, now",
                        self.maker.waiting_to_go() + book.going.count() as u64,
                    ),
                    ("alive: written views on a plane of depth", book.by_record.len() as u64),
                    ("alive: of them with a texture of numbers", with_numbers as u64),
                ])
                .collect(),
            first_difference: None,
        }
    }
}

static PLANES: OnceLock<Planes> = OnceLock::new();

thread_local! {
    /// While the game's maker runs on this thread for a view on a plane of depth: the
    /// records the heap of views asked about meanwhile. Nothing at any other time.
    static RECORDS_MADE_FOR_A_PLANE: RefCell<Option<Vec<u64>>> = const { RefCell::new(None) };
}

/// For the heap of views: the owner's number of the texture whose view has its record at
/// `record`, which is the record itself. Nothing unless the game's maker of written views
/// runs right now, on this thread, for a view on a plane of depth.
pub fn texture_of_the_record(record: u64) -> Option<u64> {
    RECORDS_MADE_FOR_A_PLANE.with_borrow_mut(|made| {
        made.as_mut()?.push(record);
        Some(record)
    })
}

extern "system" fn written_view_make(view: usize, texture: usize, description: usize, fourth: usize) -> usize {
    let planes = PLANES.get().expect("the seam is routed here only after this was set");
    let the_games = planes.the_games_maker.get().expect("set before the seam was routed");
    let places = &planes.places;
    // SAFETY: the texture and the description the game calls its maker with, live during the
    // call (read in the one build).
    let (described, facts) = unsafe {
        (
            read_description(&places.written, description),
            read_texture(&places.textures, ResourceObject(texture)),
        )
    };
    let plane = plane_written(&places.written, &described, &facts).map(|written| (texture, facts, written));
    RECORDS_MADE_FOR_A_PLANE.set(plane.is_some().then(Vec::new));
    // SAFETY: the game's own code with the game's own words.
    let result = unsafe { the_games(view, texture, description, fourth) };
    let records_made = RECORDS_MADE_FOR_A_PLANE.take();
    // The game's function answers in a byte whether it made the view.
    if result & 0xff == 0 {
        return result;
    }
    // SAFETY: the view the game's maker has just written its record into.
    let record = unsafe { record_of_the_view(&places.written, view) };
    let mut book = planes.book();
    match records_made.as_deref() {
        None | Some([]) => {}
        Some([made]) if *made == record => {}
        Some(_) => book.count("A RECORD THAT IS NOT THE VIEW'S WAS MADE WHILE A VIEW ON A PLANE WAS MADE: its slot shows nothing"),
    }
    let gone = book.made(view, record, plane);
    drop(book);
    planes.let_go(gone, now());
    result
}

/// Hears the game's maker of written views from now on; `maker` makes the textures of
/// numbers.
///
/// # Safety
/// `game` must be the running game's image with its code in place, and `seam` the installed
/// seam of `WRITTEN_VIEW_MAKE` in it.
pub unsafe fn route(game: &LocatedGame<'_>, seam: &Seam, maker: &'static dyn MakesTexturesOfNumbers) -> Result<(), String> {
    if game.discovery.is_look_alike(WRITTEN_VIEW_MAKE) {
        return Err(format!("{WRITTEN_VIEW_MAKE} is one of several functions of the same shape"));
    }
    game.code_address(WRITTEN_VIEW_MAKE)
        .map_err(|_| format!("{WRITTEN_VIEW_MAKE} is not located"))?;
    let planes = Planes {
        places: Places::of(game).map_err(|error| format!("{error:?}"))?,
        maker,
        the_heap_shows: |record, entry| super::textures_in_the_heap::the_entry_of_a_texture_is_now(OWNER, record, Some(entry)),
        the_heap_shows_no_longer: |record, texture_id| super::textures_in_the_heap::a_texture_is_shown_no_longer(OWNER, record, texture_id),
        a_table_holds_a_view_of: |depth_texture| {
            use super::views_of_target_textures::{OWNER as VIEWS, numbers_of_the_views_of};
            super::heap_of_views::a_table_holds_a_view_of(VIEWS, &numbers_of_the_views_of(ResourceObject(depth_texture)))
        },
        the_games_maker: OnceLock::new(),
        book: Mutex::default(),
    };
    // SAFETY: the seam keeps the way into the game's own function, which takes its three
    // words in registers (read in the one build).
    let the_games_own = unsafe { std::mem::transmute::<usize, FourWordFunction>(seam.original()) };
    let _ = planes.the_games_maker.set(the_games_own);
    PLANES.set(planes).map_err(|_| "routed before".to_string())?;
    seam.route_to(written_view_make as *const () as usize);
    Ok(())
}

/// The planes a dispatch copies around itself: for the views that stand in the written
/// slots of its tables made from a layout, and for the records the slots of its prepared
/// tables show (`records_shown`, as the heap of views says). A view or record the book does
/// not keep is no plane of depth and asks nothing. The texture that holds a plane is the
/// layer's texture for the depth texture, both planes in one (`textures_of_the_game`). A
/// dispatch that is refused the planes must not run with the texture of numbers alone.
///
/// # Safety
/// Every view must be a live view the game's maker of written views has made.
pub unsafe fn planes_of_a_dispatch(views: &[usize], records_shown: &[u64]) -> Result<Vec<PlaneAndNumbers>, PlaneNotCopied> {
    let Some(planes) = PLANES.get() else {
        return Ok(Vec::new());
    };
    let records: Vec<u64> = views
        .iter()
        // SAFETY: the caller's live views.
        .map(|view| unsafe { record_of_the_view(&planes.places.written, *view) })
        .chain(records_shown.iter().copied())
        .filter(|record| planes.plane_of_the_record(*record).is_some())
        .collect();
    if records.is_empty() {
        return Ok(Vec::new());
    }
    let asked = planes.planes_of_a_dispatch(&records, &|texture, _| {
        super::textures_of_the_game::TEXTURES.texture_of_the_games(texture)
    });
    planes.book().count(match &asked {
        Ok(_) => "dispatches with planes copied around them",
        Err(PlaneNotCopied::NoPlaneAtTheRecord(_)) => "DISPATCH REFUSED: a view went while the dispatch was asked",
        Err(PlaneNotCopied::NoNumbers(_)) => "DISPATCH REFUSED: no texture of numbers for a written plane",
        Err(PlaneNotCopied::TheDepthTextureIsNotTheLayers(_)) => {
            "DISPATCH REFUSED: nobody has a texture for the depth texture of a written plane"
        }
    });
    asked
}

/// The records among `shown`, what the written slots of prepared tables show by owner and
/// number, that are this owner's.
pub fn records_of_planes(shown: &[(&'static str, u64)]) -> Vec<u64> {
    shown
        .iter()
        .filter(|(owner, _)| *owner == OWNER)
        .map(|(_, record)| *record)
        .collect()
}

/// The record of the written view `view`; nothing while the planes are off.
///
/// # Safety
/// `view` must be a live view the game's maker of written views has made.
pub(super) unsafe fn record_of_a_written_view(view: usize) -> Option<u64> {
    // SAFETY: the caller's live view.
    PLANES
        .get()
        .map(|planes| unsafe { record_of_the_view(&planes.places.written, view) })
}

/// Whether one of `views`, or of the records the slots of prepared tables show
/// (`records_shown`), is a written view on a plane of depth. For a draw: the layer has no
/// copy around a draw, and leaves out one whose program writes such a view.
///
/// # Safety
/// Every view must be a live view the game's maker of written views has made.
pub unsafe fn any_is_on_a_plane_of_depth(views: &[usize], records_shown: &[u64]) -> bool {
    let Some(planes) = PLANES.get() else {
        return false;
    };
    views
        .iter()
        // SAFETY: the caller's live views.
        .map(|view| unsafe { record_of_the_view(&planes.places.written, *view) })
        .chain(records_shown.iter().copied())
        .any(|record| planes.plane_of_the_record(record).is_some())
}

/// The game gives `texture` back: the written views on its planes go with it.
pub fn a_texture_is_given_back(texture: ResourceObject) {
    if let Some(planes) = PLANES.get() {
        let gone = planes.book().given_back(texture.0);
        planes.let_go(gone, now());
    }
}

/// A pass, a clear or a copy names the game's texture `texture`, and may write it.
pub fn others_may_write(texture: ResourceObject) {
    if let Some(planes) = PLANES.get() {
        planes.book().written_by_others.insert(texture.0);
    }
}

/// The moment a view goes at; before all lists where nobody records yet.
fn now() -> Moment {
    started().map_or(Moment::BEFORE_ALL_LISTS, |started| started.queues.lists.moment())
}

/// The GPU may have run more commits: the textures whose views went before the lists that
/// have now run are hidden from programs and let go.
pub fn commits_may_have_run() {
    if let (Some(planes), Some(started)) = (PLANES.get(), started()) {
        planes.lists_have_run(started.lists_run_by_now());
    }
}

/// The written views on planes of depth so far; nothing while the maker is not heard.
pub fn report() -> Option<StageReport> {
    Some(PLANES.get()?.report())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resources::places::synthetic::value_of;
    use crate::resources::texture::{Format, SampleMode, TextureKind};
    use crate::resources::written_view::tests::fields;
    use std::sync::atomic::{AtomicU64, Ordering};

    #[derive(Default)]
    struct Device {
        made: AtomicU64,
        let_go: Mutex<Vec<TextureHandle>>,
        gives_none: bool,
    }

    impl MakesTexturesOfNumbers for Device {
        fn texture(&self, _: TargetTextureDescription) -> Option<NumbersMade> {
            (!self.gives_none).then(|| {
                let number = 100 + self.made.fetch_add(1, Ordering::Relaxed);
                NumbersMade {
                    texture: TextureHandle(number),
                    id_in_a_heap: 0x9000 + number,
                }
            })
        }

        fn waiting_to_go(&self) -> u64 {
            0
        }

        fn let_go_when_no_list_names_it(&self, texture: TextureHandle) {
            self.let_go.lock().unwrap().push(texture);
        }
    }

    fn planes(device: Device) -> (Planes, &'static Device) {
        let device: &'static Device = Box::leak(Box::new(device));
        let planes = Planes {
            places: Places {
                textures: TexturePlaces::from_fields(value_of(TEXTURE_FIELDS)).unwrap(),
                written: WrittenViewPlaces::from_fields(fields).unwrap(),
            },
            maker: device,
            the_heap_shows: |record, entry| SAID_TO_THE_HEAP.with_borrow_mut(|said| said.push((record, Some(entry.texture_id)))),
            the_heap_shows_no_longer: |record, texture_id| {
                SAID_TO_THE_HEAP.with_borrow_mut(|said| said.push((record, None)));
                HIDDEN.with_borrow_mut(|hidden| hidden.push(texture_id));
            },
            a_table_holds_a_view_of: |depth_texture| IN_A_TABLE.get() == depth_texture,
            the_games_maker: OnceLock::new(),
            book: Mutex::default(),
        };
        (planes, device)
    }

    thread_local! {
        /// What the book of the test on this thread said to the heap of views, in order.
        static SAID_TO_THE_HEAP: RefCell<Vec<(u64, Option<u64>)>> = const { RefCell::new(Vec::new()) };
        /// The ids of the textures it said go, in order.
        static HIDDEN: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
        /// The depth texture a table holds a view of; 0: none.
        static IN_A_TABLE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    const DEPTH_TEXTURE: usize = 0x5000;
    /// When the views of these tests go.
    const WENT: Moment = Moment(6);
    const TEXTURE_FIELDS: &[(&str, i64)] = &[
        ("texture_description", 0x38),
        ("texture_description_width", 0),
        ("texture_description_height", 2),
        ("texture_description_depth_or_layer_count", 4),
        ("texture_description_kind", 6),
        ("texture_description_format", 7),
        ("texture_description_sample_mode", 9),
        ("texture_description_mip_count", 10),
        ("texture_kind_of_a_volume", 5),
        ("format_with_stencil_first", 0x33),
        ("format_with_stencil_second", 0x44),
    ];

    fn facts() -> TextureFacts {
        TextureFacts {
            kind: TextureKind::Flat,
            kind_number: 2,
            format: Format(55),
            width: 512,
            height: 256,
            depth: 1,
            layer_count: 1,
            mip_count: 1,
            sample_mode: SampleMode(0),
            has_stencil_plane: false,
        }
    }

    fn depth_plane() -> PlaneWritten {
        PlaneWritten {
            plane: Plane::Depth,
            numbers: Format(56),
            mip: 0,
            first_layer: 0,
            layer_count: 1,
        }
    }

    fn make(planes: &Planes, view: usize, record: u64, depth_texture: usize) {
        let gone = planes.book().made(view, record, Some((depth_texture, facts(), depth_plane())));
        planes.let_go(gone, WENT);
    }

    #[test]
    fn the_numbers_are_made_when_first_asked_for_and_once_and_the_heap_is_told() {
        let (planes, device) = planes(Device::default());
        make(&planes, 0x10, 0x7700, DEPTH_TEXTURE);
        assert_eq!(planes.plane_of_the_record(0x7700), Some(depth_plane()));
        assert_eq!(device.made.load(Ordering::Relaxed), 0);
        let numbers = planes.numbers_made_for(0x7700).unwrap();
        assert_eq!(planes.numbers_made_for(0x7700), Some(numbers));
        assert_eq!(device.made.load(Ordering::Relaxed), 1);
        assert_eq!(planes.numbers_made_for(0x7708), None, "no such view at that record");
        assert_eq!(SAID_TO_THE_HEAP.take(), vec![(0x7700, Some(0x9000 + numbers.0))]);
    }

    #[test]
    fn a_record_is_the_owners_only_while_the_maker_runs_for_a_plane() {
        assert_eq!(texture_of_the_record(0x7700), None);
        RECORDS_MADE_FOR_A_PLANE.set(Some(Vec::new()));
        assert_eq!(texture_of_the_record(0x7700), Some(0x7700));
        assert_eq!(RECORDS_MADE_FOR_A_PLANE.take(), Some(vec![0x7700]));
        assert_eq!(texture_of_the_record(0x7700), None);
    }

    #[test]
    fn a_dispatch_gets_each_plane_once_or_the_reason() {
        let (planes, _) = planes(Device::default());
        make(&planes, 0x10, 0x7700, DEPTH_TEXTURE);
        let of_the_layer =
            |texture: ResourceObject, plane: Plane| (texture.0 == DEPTH_TEXTURE && plane == Plane::Depth).then_some(TextureHandle(7));
        // The dispatch makes the texture of numbers where there is none yet.
        let first = planes.planes_of_a_dispatch(&[0x7700], &of_the_layer).unwrap();
        let numbers = planes.numbers_made_for(0x7700).unwrap();
        assert_eq!(first[0].numbers, numbers);
        assert_eq!(
            planes.planes_of_a_dispatch(&[0x7700, 0x7700], &of_the_layer),
            Ok(vec![PlaneAndNumbers {
                written: depth_plane(),
                plane_texture: TextureHandle(7),
                numbers,
                size: [512, 256],
                numbers_hold_the_plane: true,
                nobody_reads_the_plane: false,
            }])
        );
        assert_eq!(
            planes.planes_of_a_dispatch(&[0x7700], &|_, _| None),
            Err(PlaneNotCopied::TheDepthTextureIsNotTheLayers(0x7700))
        );
        assert_eq!(
            planes.planes_of_a_dispatch(&[0x7708], &of_the_layer),
            Err(PlaneNotCopied::NoPlaneAtTheRecord(0x7708))
        );
    }

    #[test]
    fn numbers_hold_the_plane_until_something_else_may_write_it() {
        let (planes, _) = planes(Device::default());
        let held = |record| planes.planes_of_a_dispatch(&[record], &|_, _| Some(TextureHandle(7))).unwrap()[0].numbers_hold_the_plane;
        make(&planes, 0x10, 0x7700, DEPTH_TEXTURE);
        assert_eq!([held(0x7700), held(0x7700)], [false, true]);
        // The view made again: its new numbers never held the plane.
        make(&planes, 0x10, 0x7700, DEPTH_TEXTURE);
        assert_eq!([held(0x7700), held(0x7700)], [false, true]);
        // A second view with numbers of its own, for good.
        make(&planes, 0x20, 0x7800, DEPTH_TEXTURE);
        assert_eq!([held(0x7800), held(0x7800), held(0x7700)], [false; 3]);
        planes.book().given_back(DEPTH_TEXTURE);
        make(&planes, 0x30, 0x7900, DEPTH_TEXTURE);
        assert_eq!([held(0x7900), held(0x7900)], [false, true]);
        // A pass.
        planes.book().written_by_others.insert(DEPTH_TEXTURE);
        assert_eq!([held(0x7900), held(0x7900)], [false; 2]);
    }

    #[test]
    fn a_plane_nothing_reads_is_not_copied_back_until_something_names_it() {
        let (planes, _) = planes(Device::default());
        let copies = |record| {
            let plane = planes.planes_of_a_dispatch(&[record], &|_, _| Some(TextureHandle(7))).unwrap()[0];
            (!plane.numbers_hold_the_plane, !plane.nobody_reads_the_plane)
        };
        make(&planes, 0x10, 0x7700, DEPTH_TEXTURE);
        assert_eq!(copies(0x7700), (true, true));
        for _ in 1..DISPATCHES_UNREAD {
            assert_eq!(copies(0x7700), (false, true));
        }
        assert_eq!([copies(0x7700), copies(0x7700)], [(false, false); 2]);
        // A pass names it: the older plane does not go over the numbers, then both copies for good.
        planes.book().written_by_others.insert(DEPTH_TEXTURE);
        assert_eq!([copies(0x7700), copies(0x7700)], [(false, true), (true, true)]);
        // A table that held a view of another texture once.
        make(&planes, 0x20, 0x7800, DEPTH_TEXTURE + 0x100);
        IN_A_TABLE.set(DEPTH_TEXTURE + 0x100);
        copies(0x7800);
        IN_A_TABLE.set(0);
        for _ in 0..DISPATCHES_UNREAD + 2 {
            assert_eq!(copies(0x7800), (false, true));
        }
    }

    #[test]
    fn the_numbers_go_with_the_view_and_with_the_depth_texture() {
        let (planes, device) = planes(Device::default());
        make(&planes, 0x10, 0x7700, DEPTH_TEXTURE);
        make(&planes, 0x20, 0x7800, DEPTH_TEXTURE);
        make(&planes, 0x30, 0x7900, DEPTH_TEXTURE + 0x100);
        let first = planes.numbers_made_for(0x7700).unwrap();
        let second = planes.numbers_made_for(0x7800).unwrap();
        let other = planes.numbers_made_for(0x7900).unwrap();
        // The view made again, with a record elsewhere.
        make(&planes, 0x10, 0x7a00, DEPTH_TEXTURE);
        assert_eq!(planes.plane_of_the_record(0x7700), None);
        SAID_TO_THE_HEAP.take();
        planes.lists_have_run(Moment(WENT.0 - 1));
        assert!(
            device.let_go.lock().unwrap().is_empty() && SAID_TO_THE_HEAP.take().is_empty(),
            "a list recorded before the view went reads the slot when it runs"
        );
        planes.lists_have_run(WENT);
        // The heap shows it no longer before it is let go.
        assert_eq!(SAID_TO_THE_HEAP.take(), vec![(0x7700, None)]);
        assert_eq!(HIDDEN.take(), vec![0x9000 + first.0]);
        assert_eq!(*device.let_go.lock().unwrap(), vec![first]);
        // An ordinary written view made where a record stood.
        let gone = planes.book().made(0x40, 0x7800, None);
        planes.let_go(gone, WENT);
        planes.lists_have_run(WENT);
        assert_eq!(*device.let_go.lock().unwrap(), vec![first, second]);
        assert_eq!(planes.plane_of_the_record(0x7800), None);
        // The depth texture given back: the view without numbers and nothing of the other.
        let gone = planes.book().given_back(DEPTH_TEXTURE);
        assert!(gone.is_empty());
        assert_eq!(planes.plane_of_the_record(0x7a00), None);
        assert_eq!(planes.plane_of_the_record(0x7900), Some(depth_plane()));
        let gone = planes.book().given_back(DEPTH_TEXTURE + 0x100);
        assert_eq!(
            gone,
            vec![Gone {
                record: 0x7900,
                numbers: NumbersMade {
                    texture: other,
                    id_in_a_heap: 0x9000 + other.0
                }
            }]
        );
    }

    #[test]
    fn what_gets_no_numbers_is_counted() {
        let (planes, _) = planes(Device {
            gives_none: true,
            ..Device::default()
        });
        make(&planes, 0x10, 0x7700, DEPTH_TEXTURE);
        assert_eq!(planes.numbers_made_for(0x7700), None);
        assert_eq!(
            planes.planes_of_a_dispatch(&[0x7700], &|_, _| Some(TextureHandle(7))),
            Err(PlaneNotCopied::NoNumbers(0x7700))
        );
        let report = planes.report();
        let count = |name: &str| report.counts.iter().find(|(counted, _)| *counted == name).map(|(_, count)| *count);
        assert_eq!(count("NO NUMBERS: the device gave no texture"), Some(2));
        assert_eq!(count("alive: written views on a plane of depth"), Some(1));
        assert_eq!(
            count("made: a written view on the depth plane of a depth texture of format 55, as numbers of format 56"),
            Some(1)
        );
    }
}
