//! The calls of the game a streamed texture of the layer will be made, shown and let go at,
//! heard and counted; nothing is done at them yet and nothing of the host is asked. Every
//! call runs the game's own code with what the game passed.
//!
//! Six functions of the game, found by discovery, each with a seam of its own name:
//!
//! - `streamed_slot_take_in`: takes what a request brought into the record's slot: a
//!   carrier, a texture made only to hold new memory, from which the slot's texture takes
//!   the memory and the host's object and which the game then destroys in place, without
//!   its function that gives a texture back. Heard around the game's code: the slot's
//!   texture before and after.
//! - `streamed_levels_swap_in`: shows the levels a finished read brought. What it does to the
//!   view comes through the next two.
//! - `streamed_view_rewrite`: writes the view's record again, from a first level. Every
//!   rewrite comes through it, whoever asks.
//! - `streamed_view_from_level`: goes on to the rewrite where the texture has memory. Where it
//!   has none, it copies the ready record for "nothing" into the view's place itself, with
//!   two stores in its own code and no call. This is the one place that write can be heard:
//!   at the function's entry, by the question the game asks there (the texture's count of
//!   bytes is zero).
//! - `streamed_levels_memory`: the drop, which frees levels a texture has more than are
//!   wanted, in place, and writes the view itself (through the two above). Heard at its
//!   entry for the layer alone: the last moment the memory of those levels is whole.
//! - `streamed_slot_give_up`: takes the texture out of a record's slot and frees the slot. It
//!   returns the texture, which the caller then gives back like any other.
//!
//! Given back: told by the watch of `texture_release` (`texture_lives`); without that seam
//! no streamed texture is seen to go.
//!
//! **When a texture becomes known:** at the first take-in or swap-in that names it, which is
//! the first time it is to get levels. The slot's texture is older than that: the game makes
//! it from the class's description, without memory, when a record is first held, and many
//! are never filled (seams158: 221 of 715). Such a texture is nothing to the layer, nor is
//! its release. The making of textures is not heard either: what the game makes for a
//! record after the first is a carrier (seams155: 1,821 makes at 23 addresses).
//!
//! Held against the game's tables (`crate::resources::streamed_textures`) at every writing of
//! the report: for each texture a slot holds, the first level the tables say it shows
//! (its pieces less the pieces shown) against the first level last heard for it. The look is
//! from another thread and a moment old, so a few may differ while the game streams.
//!
//! All of this is read in the code of the one build. Whether the calls come as read, and
//! whether what is heard agrees with the tables, is what a run with this on says.
//!
//! The streamed textures of the layer (`streamed_textures_of_the_layer`) are told at these
//! calls too, where that is on; it acts, this counts.
//!
//! WHEN THIS CAN BE DELETED: when the streamed textures of the layer are compared with the
//! host's (`docs/textures/texture-loading.md` part 9, step 4). The seams, their names and what they tell
//! the layer stay; the counts go.
use super::answering::LocatedGame;
use super::streamed_textures_of_the_layer;
use crate::pass::bound::{ResourceObject, ViewObject};
use crate::report::StageReport;
use crate::resources::places::PlacesError;
use crate::resources::streamed_textures::{StreamedTexture, StreamedTexturePlaces, streamed_textures, texture_in_the_slot_of};
use crate::resources::streamed_views::{StreamedViewPlaces, has_no_memory, is_the_order_of_the_texture, rewrite_asked};
use crate::resources::texture::TexturePlaces;
use crate::takeover::Seam;
use std::cell::Cell;
use std::collections::BTreeMap;
use graphics_layer_metal::fast_hash::{Map as HashMap};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

/// A function of the game heard here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamedCall {
    SlotTakeIn,
    SwapIn,
    ViewRewrite,
    ViewFromLevel,
    SlotGiveUp,
    LevelsDrop,
    ViewBuild,
    RequestsDecide,
}

impl StreamedCall {
    pub const ALL: [StreamedCall; 8] = [
        StreamedCall::SlotTakeIn,
        StreamedCall::SwapIn,
        StreamedCall::ViewRewrite,
        StreamedCall::ViewFromLevel,
        StreamedCall::SlotGiveUp,
        StreamedCall::LevelsDrop,
        StreamedCall::ViewBuild,
        StreamedCall::RequestsDecide,
    ];

    /// The name of its seam, which is its name in discovery.
    pub const fn seam_name(self) -> &'static str {
        match self {
            StreamedCall::SlotTakeIn => "streamed_slot_take_in",
            StreamedCall::SwapIn => "streamed_levels_swap_in",
            StreamedCall::ViewRewrite => "streamed_view_rewrite",
            StreamedCall::ViewFromLevel => "streamed_view_from_level",
            StreamedCall::SlotGiveUp => "streamed_slot_give_up",
            StreamedCall::LevelsDrop => "streamed_levels_memory",
            StreamedCall::ViewBuild => "texture_view_build",
            StreamedCall::RequestsDecide => "streamed_requests_decide",
        }
    }

    fn heard_by(self) -> FourWordFunction {
        match self {
            StreamedCall::SlotTakeIn => slot_take_in,
            StreamedCall::SwapIn => swap_in,
            StreamedCall::ViewRewrite => view_rewrite,
            StreamedCall::ViewFromLevel => view_from_level,
            StreamedCall::SlotGiveUp => slot_give_up,
            StreamedCall::LevelsDrop => levels_drop,
            StreamedCall::ViewBuild => view_build,
            StreamedCall::RequestsDecide => requests_decide,
        }
    }
}

/// What a call wrote into the view of a streamed texture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Written {
    FromLevel(u32),
    Nothing,
}

/// The call a texture is named by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NamedBy {
    TakeIn,
    SwapIn,
}

/// Everything heard, and the textures known that have not been given back.
#[derive(Default)]
struct Heard {
    /// By texture known, what was last written into its view: nothing yet for a view that
    /// is as its build left it.
    views: HashMap<usize, Option<Written>>,
    most_alive: u64,
    counts: BTreeMap<&'static str, u64>,
}

impl Heard {
    fn count(&mut self, what: &'static str) {
        *self.counts.entry(what).or_default() += 1;
    }

    /// A take-in or a swap-in names `texture`: it is known from the first of them.
    fn named(&mut self, texture: ResourceObject, by: NamedBy) {
        if self.views.contains_key(&texture.0) {
            return;
        }
        self.views.insert(texture.0, None);
        self.count(match by {
            NamedBy::TakeIn => "known: first named by a take-in",
            NamedBy::SwapIn => "known: first named by a swap-in",
        });
        self.most_alive = self.most_alive.max(self.views.len() as u64);
    }

    /// The game's function that takes a request in has run: what the slot held before, and
    /// what it holds now.
    fn slot_took_in(&mut self, before: Option<ResourceObject>, now: Option<ResourceObject>) {
        self.count(match (before, now) {
            (_, None) => "slot took in: it holds no texture afterwards",
            (Some(before), Some(now)) if before == now => "slot took in: its texture stays",
            (Some(_), Some(_)) => "slot took in: another texture in place of the one it held",
            (None, Some(_)) => "slot took in: its first texture",
        });
        if let Some(now) = now {
            self.named(now, NamedBy::TakeIn);
        }
    }

    fn swapped_in(&mut self, in_the_slot: Option<ResourceObject>) {
        match in_the_slot {
            None => self.count("swap-in: the slot holds no texture"),
            Some(texture) => {
                self.count("swap-in");
                self.named(texture, NamedBy::SwapIn);
            }
        }
    }

    fn view_written(&mut self, texture: ResourceObject, now: Written) {
        let what = match (self.views.insert(texture.0, Some(now)), now) {
            (None, _) => "view written: of a texture not heard before",
            (Some(Some(Written::Nothing)), Written::Nothing) => "view written: nothing, after nothing",
            (Some(_), Written::Nothing) => "view written: nothing",
            (Some(None), Written::FromLevel(_)) => "view written: from a level, the first time",
            (Some(Some(Written::Nothing)), Written::FromLevel(_)) => "view written: from a level, after nothing",
            (Some(Some(Written::FromLevel(before))), Written::FromLevel(level)) => match level.cmp(&before) {
                std::cmp::Ordering::Less => "view written: from a finer level",
                std::cmp::Ordering::Greater => "view written: from a coarser level",
                std::cmp::Ordering::Equal => "view written: from the level it had",
            },
        };
        self.count(what);
        self.most_alive = self.most_alive.max(self.views.len() as u64);
    }

    fn slot_given_up(&mut self, texture: Option<ResourceObject>) {
        self.count(match texture.map(|texture| self.views.contains_key(&texture.0)) {
            None => "slot given up: it held no texture",
            Some(true) => "slot given up: with a texture known",
            Some(false) => "slot given up: with a texture never named",
        });
    }

    fn given_back(&mut self, texture: ResourceObject) {
        if self.views.remove(&texture.0).is_some() {
            self.count("given back");
        }
    }

    /// One texture a slot of the game's tables holds, against what was heard of it.
    fn hold_against(&self, in_the_tables: &StreamedTexture, counts: &mut BTreeMap<&'static str, u64>) {
        let first_level = in_the_tables.piece_count - in_the_tables.pieces_shown;
        let what = match (self.views.get(&in_the_tables.texture.0), in_the_tables.pieces_shown) {
            (None, 0) => "tables: shows no piece and was not heard",
            (None, _) => "tables: has pieces and was not heard",
            (Some(None), _) => "tables: known, its view never heard written",
            (Some(Some(Written::Nothing)), 0) => "tables: shows no piece, heard: nothing",
            (Some(Some(Written::FromLevel(_))), 0) => "tables: shows no piece, heard: from a level",
            (Some(Some(Written::Nothing)), _) => "tables: shows pieces, heard: nothing",
            (Some(Some(Written::FromLevel(level))), _) if *level == first_level => "tables: shows pieces, heard: from the same first level",
            (Some(Some(Written::FromLevel(_))), _) => "tables: shows pieces, heard: from another first level",
        };
        *counts.entry(what).or_default() += 1;
    }

    fn report(&self, held_against_the_tables: BTreeMap<&'static str, u64>) -> StageReport {
        let alive = [
            ("alive now: known and not given back", self.views.len() as u64),
            ("alive at most", self.most_alive),
        ];
        StageReport {
            name: "streamed_texture_calls".to_string(),
            counts: self
                .counts
                .iter()
                .map(|(what, count)| (*what, *count))
                .chain(alive)
                .chain(held_against_the_tables)
                .collect(),
            first_difference: None,
        }
    }
}

/// Where the game keeps what the calls and the tables are read by. From discovery.
struct Places {
    views: StreamedViewPlaces,
    textures: TexturePlaces,
    streamed: StreamedTexturePlaces,
    image_base: usize,
}

impl Places {
    fn of(game: &LocatedGame<'_>) -> Result<Self, PlacesError> {
        Ok(Self {
            views: StreamedViewPlaces::from_fields(|field| game.field(field))?,
            textures: TexturePlaces::from_fields(|field| game.field(field))?,
            streamed: StreamedTexturePlaces::from_fields(|field| game.field(field))?,
            image_base: game.base,
        })
    }
}

struct Hearing {
    places: Places,
    heard: Mutex<Heard>,
}

impl Hearing {
    fn heard(&self) -> MutexGuard<'_, Heard> {
        self.heard.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

type FourWordFunction = unsafe extern "system" fn(usize, usize, usize, usize) -> usize;

static HEARING: OnceLock<Hearing> = OnceLock::new();
static THE_GAMES: [OnceLock<FourWordFunction>; StreamedCall::ALL.len()] = [const { OnceLock::new() }; StreamedCall::ALL.len()];

fn hearing() -> &'static Hearing {
    HEARING.get().expect("a seam is routed here only after this was set")
}

/// Runs the game's own function, kept by the seam, with what the game passed.
fn the_games(call: StreamedCall, words: [usize; 4]) -> usize {
    let function = THE_GAMES[call as usize]
        .get()
        .expect("a seam is routed here only after this was set");
    // SAFETY: the game's own code with the game's own words; none of these functions takes
    // more than the four words of the registers (read in the one build).
    unsafe { function(words[0], words[1], words[2], words[3]) }
}

extern "system" fn slot_take_in(record: usize, request: usize, third: usize, fourth: usize) -> usize {
    let places = &hearing().places;
    // SAFETY: the record the game hands its own function, which reads the same slot of it.
    let in_the_slot = || unsafe { texture_in_the_slot_of(&places.streamed, places.image_base, record) };
    let before = in_the_slot();
    let result = the_games(StreamedCall::SlotTakeIn, [record, request, third, fourth]);
    let now = in_the_slot();
    hearing().heard().slot_took_in(before, now);
    if let Some(texture) = now {
        streamed_textures_of_the_layer::a_texture_is_named(texture);
    }
    result
}

extern "system" fn swap_in(record: usize, read: usize, third: usize, fourth: usize) -> usize {
    let hearing = hearing();
    let places = &hearing.places;
    // SAFETY: the record the game hands its own function, which reads the same slot of it.
    let in_the_slot = unsafe { texture_in_the_slot_of(&places.streamed, places.image_base, record) };
    hearing.heard().swapped_in(in_the_slot);
    if let Some(texture) = in_the_slot {
        streamed_textures_of_the_layer::a_texture_is_named(texture);
        // SAFETY: the slot's live texture, before the game's code changes its memory.
        unsafe { streamed_textures_of_the_layer::the_memory_of_a_texture_is_about_to_change(texture) };
    }
    the_games(StreamedCall::SwapIn, [record, read, third, fourth])
}

extern "system" fn levels_drop(record: usize, request: usize, third: usize, fourth: usize) -> usize {
    let hearing = hearing();
    let places = &hearing.places;
    // SAFETY: the record the game hands its own function, which reads the same slot of it.
    let in_the_slot = unsafe { texture_in_the_slot_of(&places.streamed, places.image_base, record) };
    hearing.heard().count("drop");
    if let Some(texture) = in_the_slot {
        // SAFETY: the slot's live texture, before the game's code frees any of its memory.
        unsafe { streamed_textures_of_the_layer::the_memory_of_a_texture_is_about_to_change(texture) };
    }
    the_games(StreamedCall::LevelsDrop, [record, request, third, fourth])
}

extern "system" fn view_rewrite(view: usize, first_level: usize, order: usize, fourth: usize) -> usize {
    let hearing = hearing();
    let places = &hearing.places;
    // SAFETY: the game writes the view of a live texture, and its function reads the same
    // places of the two before anything else. The level is a word of 32 bits in its call.
    let (texture, level) = unsafe { rewrite_asked(&places.views, &places.textures, ViewObject(view), first_level as u32) };
    let mut heard = hearing.heard();
    heard.view_written(texture, Written::FromLevel(level));
    // The order is a word of 32 bits in the game's call.
    heard.count(match is_the_order_of_the_texture(&places.views, order as u32) {
        true => "view rewritten: in the order of the texture's components",
        false => "VIEW REWRITTEN: IN ANOTHER ORDER OF THE COMPONENTS",
    });
    drop(heard);
    // SAFETY: the live texture of the view the game is about to write.
    unsafe { streamed_textures_of_the_layer::a_view_is_written_from(texture, level) };
    the_games(StreamedCall::ViewRewrite, [view, first_level, order, fourth])
}

extern "system" fn view_from_level(texture: usize, order: usize, first_level: usize, fourth: usize) -> usize {
    let hearing = hearing();
    // The order is a word of 32 bits in the game's call.
    hearing
        .heard()
        .count(match is_the_order_of_the_texture(&hearing.places.views, order as u32) {
            true => "view from a level asked: in the order of the texture's components",
            false => "VIEW FROM A LEVEL ASKED: IN ANOTHER ORDER OF THE COMPONENTS",
        });
    // SAFETY: the texture whose view the game is about to write; its function asks the same
    // of it first.
    if unsafe { has_no_memory(&hearing.places.views, ResourceObject(texture)) } {
        hearing.heard().view_written(ResourceObject(texture), Written::Nothing);
        streamed_textures_of_the_layer::a_view_is_written_as_nothing(ResourceObject(texture));
    }
    the_games(StreamedCall::ViewFromLevel, [texture, order, first_level, fourth])
}

thread_local! {
    /// How deep this thread is inside the game's deciding of the streamed requests.
    static DECIDING_REQUESTS: Cell<u32> = const { Cell::new(0) };
    /// While the game builds a view on this thread: the texture it is a view of, and what
    /// the streamed textures said of it.
    static THE_VIEW_BEING_BUILT: Cell<Option<(usize, &'static str)>> = const { Cell::new(None) };
}

/// The texture of the game's whose view the game is building on this thread; nothing
/// outside the game's building of a view. The device is not told the texture where the
/// game has it write a view of memory at an address: the building call says it.
pub fn texture_of_the_view_being_built() -> Option<ResourceObject> {
    THE_VIEW_BEING_BUILT.get().map(|(texture, _)| ResourceObject(texture))
}

/// What the streamed textures said of the view the game is building on this thread;
/// nothing outside the game's building of a view. For whoever says why a record made now is
/// nobody's (`super::owners_asked`).
pub fn said_of_the_view_being_built() -> Option<&'static str> {
    THE_VIEW_BEING_BUILT.get().map(|(_, said)| said)
}

/// `arguments`: the view, its texture, the description and a fourth word, as the game
/// passed them.
fn the_games_building_of_a_view(said: &'static str, arguments: [usize; 4]) -> usize {
    let outside = THE_VIEW_BEING_BUILT.replace(Some((arguments[1], said)));
    let result = the_games(StreamedCall::ViewBuild, arguments);
    THE_VIEW_BEING_BUILT.set(outside);
    result
}

/// The game goes over its ring of requests: what it makes inside are carriers, textures on
/// memory no read has filled yet, whose memory a slot's texture takes (`docs/textures/texture-loading.md`
/// 7.10). Their views are built like any other texture's, so the building is told apart here.
extern "system" fn requests_decide(ring: usize, second: usize, third: usize, fourth: usize) -> usize {
    DECIDING_REQUESTS.with(|depth| depth.set(depth.get() + 1));
    let result = the_games(StreamedCall::RequestsDecide, [ring, second, third, fourth]);
    DECIDING_REQUESTS.with(|depth| depth.set(depth.get() - 1));
    result
}

/// The game builds a view of a texture: of every texture, once, when it is made. A texture
/// whose bytes lie in the game's memory then, and that no request of the streaming is being
/// decided for, is whole from this moment.
extern "system" fn view_build(view: usize, texture: usize, description: usize, fourth: usize) -> usize {
    let hearing = hearing();
    // Without the other seam a carrier cannot be told from a texture that is whole.
    let not_taken = if THE_GAMES[StreamedCall::RequestsDecide as usize].get().is_none() {
        Some("VIEW BUILT: THE DECIDING OF THE REQUESTS IS NOT HEARD, NO TEXTURE IS TAKEN AS WHOLE")
    } else if DECIDING_REQUESTS.with(Cell::get) != 0 {
        Some("view built: inside the deciding of the requests, a carrier's")
    } else {
        None
    };
    if let Some(why) = not_taken {
        hearing.heard().count(why);
        return the_games_building_of_a_view(why, [view, texture, description, fourth]);
    }
    // SAFETY: the texture and the view the game hands its own constructor, both made before
    // the call (read in the one build: the texture's maker returns before it).
    let told = unsafe { streamed_textures_of_the_layer::a_view_is_about_to_be_built(ResourceObject(texture), view) };
    hearing.heard().count(told);
    let result = the_games_building_of_a_view(told, [view, texture, description, fourth]);
    // SAFETY: as above; the view has its record now.
    unsafe { streamed_textures_of_the_layer::a_view_is_built(ResourceObject(texture)) };
    result
}

extern "system" fn slot_give_up(record: usize, slot: usize, third: usize, fourth: usize) -> usize {
    let texture = the_games(StreamedCall::SlotGiveUp, [record, slot, third, fourth]);
    hearing().heard().slot_given_up((texture != 0).then_some(ResourceObject(texture)));
    texture
}

/// The game gives `texture` back. Nothing while no streamed call is heard.
pub fn a_texture_is_given_back(texture: ResourceObject) {
    if let Some(hearing) = HEARING.get() {
        hearing.heard().given_back(texture);
    }
}

/// Hears `call` from now on. The functions are known by their shapes alone, so each is heard
/// only where exactly one function of the image has its shape.
///
/// # Safety
/// `game` must be the running game's image with its code in place, and `seam` the installed
/// seam of `call` in it.
pub unsafe fn route(call: StreamedCall, game: &LocatedGame<'_>, seam: &Seam) -> Result<(), String> {
    let name = call.seam_name();
    if game.discovery.is_look_alike(name) {
        return Err(format!("{name} is one of several functions of the same shape"));
    }
    game.code_address(name).map_err(|_| format!("{name} is not located"))?;
    if HEARING.get().is_none() {
        let places = Places::of(game).map_err(|error| format!("{error:?}"))?;
        let _ = HEARING.set(Hearing {
            places,
            heard: Mutex::default(),
        });
    }
    // SAFETY: the seam keeps the way into the game's own function, which takes its words in
    // registers (read in the one build).
    let the_games_own = unsafe { std::mem::transmute::<usize, FourWordFunction>(seam.original()) };
    THE_GAMES[call as usize]
        .set(the_games_own)
        .map_err(|_| "routed before".to_string())?;
    seam.route_to(call.heard_by() as *const () as usize);
    Ok(())
}

/// What the calls have told so far, held against the game's tables as they are at this
/// moment; nothing while no call is heard.
pub fn report() -> Option<StageReport> {
    let hearing = HEARING.get()?;
    let places = &hearing.places;
    // The tables are looked at first and by themselves, so that no call of the game waits
    // for the look.
    let mut in_the_tables = Vec::new();
    // SAFETY: the places were read from the image mapped at this base; the tables stand
    // while the game runs (`streamed_textures`).
    unsafe {
        streamed_textures(&places.streamed, &places.textures, places.image_base, |texture| {
            in_the_tables.push(texture)
        });
    }
    let heard = hearing.heard();
    let mut held_against_the_tables = BTreeMap::new();
    for texture in &in_the_tables {
        heard.hold_against(texture, &mut held_against_the_tables);
    }
    Some(heard.report(held_against_the_tables))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resources::texture::{Format, SampleMode, TextureFacts, TextureKind};

    const A: ResourceObject = ResourceObject(0x1000);
    const B: ResourceObject = ResourceObject(0x2000);

    fn count(report: &StageReport, name: &str) -> Option<u64> {
        report.counts.iter().find(|(counted, _)| *counted == name).map(|(_, count)| *count)
    }

    fn in_the_tables(texture: ResourceObject, piece_count: u32, pieces_shown: u32) -> StreamedTexture {
        StreamedTexture {
            texture,
            whole: TextureFacts {
                kind: TextureKind::Flat,
                kind_number: 1,
                format: Format(71),
                width: 1024,
                height: 1024,
                depth: 1,
                layer_count: 1,
                mip_count: 11,
                sample_mode: SampleMode(0),
                has_stencil_plane: false,
            },
            piece_count,
            pieces_shown,
            bytes_shown: 0,
        }
    }

    #[test]
    fn a_life_is_heard_from_the_slot_to_the_giving_back() {
        let mut heard = Heard::default();
        // The slot holds its texture before the first request: the take-in names it.
        heard.slot_took_in(Some(A), Some(A));
        heard.swapped_in(Some(B));
        heard.swapped_in(Some(A));
        heard.swapped_in(None);
        heard.slot_took_in(None, None);
        heard.slot_took_in(Some(A), Some(A));
        heard.view_written(A, Written::FromLevel(5));
        heard.view_written(A, Written::FromLevel(2));
        heard.view_written(A, Written::FromLevel(2));
        heard.view_written(A, Written::FromLevel(4));
        heard.view_written(A, Written::Nothing);
        heard.view_written(A, Written::FromLevel(5));
        heard.slot_given_up(Some(A));
        heard.slot_given_up(None);
        heard.given_back(A);
        heard.given_back(ResourceObject(0x3000));
        let report = heard.report(BTreeMap::new());
        assert_eq!(count(&report, "known: first named by a take-in"), Some(1));
        assert_eq!(count(&report, "known: first named by a swap-in"), Some(1));
        assert_eq!(count(&report, "swap-in"), Some(2));
        assert_eq!(count(&report, "swap-in: the slot holds no texture"), Some(1));
        assert_eq!(count(&report, "slot took in: it holds no texture afterwards"), Some(1));
        assert_eq!(count(&report, "slot took in: its texture stays"), Some(2));
        assert_eq!(count(&report, "view written: from a level, the first time"), Some(1));
        assert_eq!(count(&report, "view written: from a finer level"), Some(1));
        assert_eq!(count(&report, "view written: from the level it had"), Some(1));
        assert_eq!(count(&report, "view written: from a coarser level"), Some(1));
        assert_eq!(count(&report, "view written: nothing"), Some(1));
        assert_eq!(count(&report, "view written: from a level, after nothing"), Some(1));
        assert_eq!(count(&report, "slot given up: with a texture known"), Some(1));
        assert_eq!(count(&report, "slot given up: it held no texture"), Some(1));
        assert_eq!(count(&report, "given back"), Some(1));
        assert_eq!(count(&report, "alive now: known and not given back"), Some(1));
        assert_eq!(count(&report, "alive at most"), Some(2));
    }

    #[test]
    fn what_is_heard_is_held_against_the_first_level_the_tables_show() {
        let mut heard = Heard::default();
        heard.named(A, NamedBy::TakeIn);
        heard.named(B, NamedBy::TakeIn);
        heard.view_written(A, Written::FromLevel(3));
        let held = |heard: &Heard, texture: StreamedTexture| {
            let mut counts = BTreeMap::new();
            heard.hold_against(&texture, &mut counts);
            counts.into_keys().next().unwrap()
        };
        // Five pieces of which two are shown: the view starts at level three.
        assert_eq!(
            held(&heard, in_the_tables(A, 5, 2)),
            "tables: shows pieces, heard: from the same first level"
        );
        assert_eq!(
            held(&heard, in_the_tables(A, 5, 3)),
            "tables: shows pieces, heard: from another first level"
        );
        assert_eq!(held(&heard, in_the_tables(A, 5, 0)), "tables: shows no piece, heard: from a level");
        assert_eq!(held(&heard, in_the_tables(B, 5, 1)), "tables: known, its view never heard written");
        heard.view_written(B, Written::Nothing);
        assert_eq!(held(&heard, in_the_tables(B, 5, 0)), "tables: shows no piece, heard: nothing");
        assert_eq!(held(&heard, in_the_tables(B, 5, 1)), "tables: shows pieces, heard: nothing");
        assert_eq!(
            held(&heard, in_the_tables(ResourceObject(0x3000), 5, 1)),
            "tables: has pieces and was not heard"
        );
        assert_eq!(
            held(&heard, in_the_tables(ResourceObject(0x3000), 5, 0)),
            "tables: shows no piece and was not heard"
        );
    }

    #[test]
    fn the_roads_that_did_not_run_have_rows_of_their_own() {
        let mut heard = Heard::default();
        heard.slot_took_in(None, Some(A));
        heard.slot_took_in(Some(A), Some(B));
        let report = heard.report(BTreeMap::new());
        assert_eq!(count(&report, "slot took in: its first texture"), Some(1));
        assert_eq!(count(&report, "slot took in: another texture in place of the one it held"), Some(1));
        assert_eq!(count(&report, "known: first named by a take-in"), Some(2));
    }

    #[test]
    fn a_view_written_for_a_texture_not_heard_to_enter_a_slot_is_counted_and_followed_from_then() {
        let mut heard = Heard::default();
        heard.view_written(A, Written::FromLevel(4));
        heard.view_written(A, Written::FromLevel(1));
        heard.slot_given_up(Some(B));
        let report = heard.report(BTreeMap::new());
        assert_eq!(count(&report, "view written: of a texture not heard before"), Some(1));
        assert_eq!(count(&report, "view written: from a finer level"), Some(1));
        assert_eq!(count(&report, "slot given up: with a texture never named"), Some(1));
    }

    #[test]
    fn every_call_has_a_seam_of_a_name_of_its_own() {
        let names: std::collections::BTreeSet<_> = StreamedCall::ALL.iter().map(|call| call.seam_name()).collect();
        assert_eq!(names.len(), StreamedCall::ALL.len());
        for (number, call) in StreamedCall::ALL.iter().enumerate() {
            assert_eq!(*call as usize, number);
        }
    }
}
