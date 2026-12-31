//! The textures the GPU writes, in the running game: who tells the book of them
//! (`crate::target_textures`), who asks it, and its report. Thin: the rules are the book's
//! and those of `translation::target_textures`.
//!
//! **Which.** Every texture of the game of a kind the layer makes: a colour target, a
//! texture programs write, or both, and a depth target in one form; one sample, of rows and
//! columns, with an allocation of its own or placed in memory sga was given or took. Where
//! the game's shares that memory with others the layer's has memory of its own, counted. Each is made by
//! the layer's own library when the game has made its texture, and said to the one place
//! that answers for the game's textures (`textures_of_the_game`): the copies and the present
//! find it there. A texture of the kind that is not made is said there as refused, with why,
//! and so is a depth target, which only passes are given.
//!
//! **Who asks.** A pass for the texture of a target (`texture_of_a_colour_target`,
//! `texture_of_a_depth_target`): the game's texture as the target view sees it.
//!
//! **Programs** find a texture through the records of its views: `views_of_target_textures`
//! is told where one stands and goes, and asks for what a view shows (`shown_to_programs`).
//!
//! **When one goes.** The game gives its texture back: told by the watch of that function.
//! The layer's is hidden from programs once every list recorded by then has run, and let go
//! once every list recorded up to the hiding has run (`commits_may_have_run`,
//! called after each round of paying).
use super::answering::LocatedGame;
use super::textures_of_the_game::TEXTURES;
use super::textures_on_the_games_memory::{NotOnItsMemory, storage_for};
use crate::pass::bound::{BoundTarget, ResourceObject};
use crate::platform::resource_object::said_of;
use crate::platform::start::started;
use crate::report::{StageReport, count_name_kept_once};
use crate::resources::places::PlacesError;
use crate::resources::resource::{ResourcePlaces, read_resource};
use crate::resources::texture::{SampleCountPlaces, TexturePlaces, read_texture, sample_count};
use crate::resources::texture_memory::{TextureMemoryPlaces, read_texture_memory};
use crate::resources::texture_origin::{
    GivenWithATexture, HowATextureWasMade, TextureOriginPlaces, read_how_it_was_made, read_work_of_the_gpu,
};
use crate::resources::texture_sharing::{Sharers, SharersPlaces, read_sharers};
use crate::resources::view::{TargetViewFormatPlace, read_target_view_format};
use crate::submission::lists_of_the_game::Moment;
use crate::target_textures::{AttachedTexture, NoTextureOfATarget, NoView, TargetTextures};
use crate::translation::target_formats::pixel_format_of_a_colour_target;
use crate::translation::target_textures::{SamplesOfATexel, TargetKind, TextureNotMade, target_texture_of_the_layer};
use crate::translation::views_for_programs::{NotShown, ShownToPrograms, VIEW_WORD_COUNT, view_for_programs};
use graphics_layer_metal::library_memory::MadeTexture;
use graphics_layer_metal::library_target_textures::NoTargetTexture;
use graphics_layer_metal::native_library::NativeLibrary;
use graphics_layer_metal::pixel_format::TargetPixelFormat;
use graphics_layer_metal::target_texture::{PlaceTheGameShares, StorageMode};
use std::collections::BTreeMap;
use graphics_layer_metal::fast_hash::{Map as HashMap, Set as HashSet};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

/// The name of the report, and of the owner the textures are said by.
pub const NAME: &str = "target_textures_of_the_layer";

/// One line of the report: what the game made, by what became of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Counted {
    TexturesTheGameMade,
    NotOfAKindTheLayerMakes(TextureNotMade),
    NotPlacedInMemoryOfSga,
    SharesMemory(Sharers),
    /// The game asks for it in rows: whether it lies on the game's memory.
    InRows(Result<(), NotOnItsMemory>),
    NotMade(NoTargetTexture),
    Made(TargetKind),
    NoTextureForATarget(NoTextureOfATarget),
    /// A target on a texture the layer made none for, by the row its making was counted in;
    /// nothing for a texture the layer did not hear being made.
    TargetOnATextureNotMade(Option<&'static str>),
}

const NOT_PLACED: &str = "REFUSED: a texture the GPU writes on a ready resource or placed at once in memory handed in";
const SHARES_MEMORY: &str = "made with memory of its own, where the game's shares its memory with others";
const NOT_MADE: &str = "REFUSED: a texture the GPU writes that the layer's library did not make";

impl Counted {
    fn name(self) -> &'static str {
        match self {
            Counted::TexturesTheGameMade => "textures the game made",
            Counted::NotOfAKindTheLayerMakes(why) => count_name_kept_once(format!("not of a kind the layer makes: {}", refusal_text(why))),
            Counted::NotPlacedInMemoryOfSga => NOT_PLACED,
            Counted::SharesMemory(sharers) => count_name_kept_once(format!("{SHARES_MEMORY}: {sharers:?}")),
            Counted::InRows(Ok(())) => "made on the game's own memory: asked for in rows",
            Counted::InRows(Err(why)) => count_name_kept_once(format!("asked for in rows, not on the game's memory: {why:?}")),
            Counted::NotMade(why) => count_name_kept_once(format!("{NOT_MADE}: {why:?}")),
            Counted::Made(TargetKind::Colour) => "made: colour targets",
            Counted::Made(TargetKind::ColourThatProgramsWriteToo) => "made: colour targets that programs write too",
            Counted::Made(TargetKind::WrittenByProgramsAlone) => "made: written by programs alone",
            Counted::Made(TargetKind::Depth) => "made: depth targets",
            Counted::NoTextureForATarget(NoTextureOfATarget::FormatOfTheView(format)) => count_name_kept_once(format!(
                "REFUSED for a target: the view names format {format}, which has no pixel format"
            )),
            Counted::NoTextureForATarget(NoTextureOfATarget::NoView(why)) => {
                count_name_kept_once(format!("REFUSED for a target: {}", why.in_words()))
            }
            Counted::TargetOnATextureNotMade(Some(row)) => count_name_kept_once(format!("a target on a texture counted as: {row}")),
            Counted::TargetOnATextureNotMade(None) => "a target on a texture the layer did not hear being made",
        }
    }
}

fn refusal_text(why: TextureNotMade) -> String {
    match why {
        TextureNotMade::PlainMemoryForTheCpu => "plain memory for the CPU".to_string(),
        TextureNotMade::NotSaidToBeARenderTarget => "not said to be a render target".to_string(),
        TextureNotMade::SaidToBeADepthTargetToo => "said to be a depth target too".to_string(),
        TextureNotMade::ProgramsCannotWriteTheFormat(format) => format!("programs write it and Metal lets none write format {format}"),
        TextureNotMade::NothingOnTheGpuWritesIt => "neither a target nor written by programs".to_string(),
        TextureNotMade::KindOfTexture(kind) => format!("kind of texture {kind}"),
        TextureNotMade::Multisampled(mode) => format!("sample mode {mode}"),
        TextureNotMade::Format(format) => format!("format {format}"),
        TextureNotMade::DepthFormat(format) => format!("a depth target of format {format}"),
    }
}

/// Where the game keeps what a texture the GPU writes is described by. From discovery.
struct Places {
    resources: ResourcePlaces,
    textures: TexturePlaces,
    samples: SampleCountPlaces,
    /// Where the game's image is mapped: its table of sample counts lies in it.
    image_base: usize,
    memory: TextureMemoryPlaces,
    origin: TextureOriginPlaces,
    sharers: SharersPlaces,
    format_of_a_target_view: TargetViewFormatPlace,
}

struct Kept {
    book: TargetTextures<NativeLibrary>,
    counts: BTreeMap<Counted, u64>,
    /// The textures of the game the layer made none for, each with the row it was counted in,
    /// from its making until the game gives it back: a target on one is named by that row.
    not_made: HashMap<usize, &'static str>,
    /// The textures seen in a format that is not theirs, by texture; and by what they are, how
    /// many there were and the bytes of their texels. Metal compresses no texture made to be
    /// seen so, which every one is made for: what these say is which have to be.
    seen_in_another_format: HashSet<usize>,
    of_another_format: BTreeMap<String, [u64; 2]>,
}

impl Kept {
    /// `texture` is seen in `pixel_format`. The sRGB form of a texture's own format is no other
    /// format to Metal: it makes that view of any texture.
    fn is_seen_in(&mut self, texture: ResourceObject, pixel_format: TargetPixelFormat) {
        let Some((_, made_as)) = self.book.texture_of(texture) else {
            return;
        };
        let (TargetPixelFormat::Colour(own), TargetPixelFormat::Colour(seen)) = (made_as.pixel_format, pixel_format) else {
            return;
        };
        if own.without_srgb() == seen.without_srgb() || !self.seen_in_another_format.insert(texture.0) {
            return;
        }
        let bytes = made_as.byte_count_of_the_texels();
        let what = format!(
            "seen in another format: {own:?} as {seen:?}, {} x {}, {} levels, usage {:#x}",
            made_as.width,
            made_as.height,
            made_as.mip_count,
            made_as.making.usage.metal_number()
        );
        let [count, all_bytes] = self.of_another_format.entry(what).or_default();
        *count += 1;
        *all_bytes += bytes;
    }

    fn count(&mut self, counted: Counted) {
        *self.counts.entry(counted).or_default() += 1;
    }

    fn count_as_not_made(&mut self, texture: ResourceObject, counted: Counted) {
        self.count(counted);
        self.not_made.insert(texture.0, counted.name());
    }
}

struct Layer {
    places: Places,
    kept: Mutex<Kept>,
}

impl Layer {
    fn kept(&self) -> MutexGuard<'_, Kept> {
        // A panic under the lock leaves the book between two of its own calls: nothing half
        // written is read from it.
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

static LAYER: OnceLock<Layer> = OnceLock::new();

impl Places {
    fn of(game: &LocatedGame<'_>) -> Result<Self, PlacesError> {
        let field = |name: &'static str| game.field(name);
        Ok(Self {
            resources: ResourcePlaces::from_fields(field)?,
            textures: TexturePlaces::from_fields(field)?,
            samples: SampleCountPlaces::from_fields(field)?,
            image_base: game.base,
            memory: TextureMemoryPlaces::from_fields(field)?,
            origin: TextureOriginPlaces::from_fields(field)?,
            sharers: SharersPlaces::from_fields(field)?,
            format_of_a_target_view: TargetViewFormatPlace::from_fields(field)?,
        })
    }
}

/// Whether discovery has every place of the game's that `turn_on` reads: asked before
/// anything is started, and of the game's file by the tests.
pub fn places_stand(game: &LocatedGame<'_>) -> Result<(), PlacesError> {
    Places::of(game).map(|_| ())
}

/// From now on the textures the GPU writes are made by `library`, as the game makes its own.
/// To be called before the game makes a texture: one made earlier has none of the layer's.
pub fn turn_on(game: &LocatedGame<'_>, library: NativeLibrary) -> Result<(), PlacesError> {
    let layer = Layer {
        places: Places::of(game)?,
        kept: Mutex::new(Kept {
            book: TargetTextures::new(library),
            counts: BTreeMap::new(),
            not_made: HashMap::default(),
            seen_in_another_format: HashSet::default(),
            of_another_format: BTreeMap::new(),
        }),
    };
    // A second call changes nothing: the first book holds the textures.
    let _ = LAYER.set(layer);
    crate::frame_book::pictures_of_the_run::the_textures_are_seen_by(seen_by_a_handle);
    Ok(())
}

/// The moment something is taken away at; before all lists where nobody records yet.
fn now() -> Moment {
    started().map_or(Moment::BEFORE_ALL_LISTS, |started| started.queues.lists.moment())
}

/// A texture with no sharers, and one that owns its memory: the bit at which the game does
/// not ask for sharers is the bit that says so (`resource_owns_its_memory_bit`, the same
/// word and bit in the one build), and memory a texture owns no other texture lies in.
fn shares_with_none(sharers: Sharers) -> bool {
    matches!(sharers, Sharers::None | Sharers::NotAskedByTheGame)
}

/// Why a texture the GPU writes gets no texture of the layer's, from where its bytes lie:
/// nothing for one placed in memory of sga's, and for one with an allocation of its own (the
/// back buffers: the two the game made so in play, seams202). The other two ways no texture
/// the GPU writes was made in play (seams202), so what the game means by them is not known.
fn refused_for_its_memory(how: HowATextureWasMade) -> Option<(Counted, &'static str)> {
    match how {
        HowATextureWasMade::WithAnAllocationOfItsOwn | HowATextureWasMade::PlacedInMemoryGivenOrTaken => None,
        _ => Some((Counted::NotPlacedInMemoryOfSga, NOT_PLACED)),
    }
}

/// Whether the layer's texture has memory of its own where the game's lies in memory other
/// textures lie in too. The game uses such textures in turn: before one is used it hands the
/// memory over from the rest (`resources/texture_sharing.rs`), and what the one before left
/// there is not the next one's picture. So each has a texture of its own; the cost is the
/// memory the game saves by the sharing, counted by this row.
fn has_memory_of_its_own_where_the_games_shares(how: HowATextureWasMade, sharers: Sharers) -> bool {
    how == HowATextureWasMade::PlacedInMemoryGivenOrTaken && !shares_with_none(sharers)
}

/// Whether a texture of the game's pool of targets takes turns with the others in heaps of the layer, as it does
/// on the console, where the pool gives 511 textures of 1,434 MiB together 346 MiB (Series X mode). The pool
/// (the game's function at 0x142473E20) maps scattered pages of 64 KiB into each texture and gives a page to two
/// textures only where the stages of one end before those of the other begin, so the layer lays them out itself
/// by those stages (`read_stages_in_a_pool`). All kinds do, unless `GRAPHICS_LAYER_TARGETS_TAKE_TURNS` names
/// fewer: a bit for each, 1 colour targets, 2 colour targets programs write too, 4 written by programs alone,
/// 8 depth targets; 0 gives every texture memory of its own again.
fn takes_turns(kind: TargetKind) -> bool {
    static KINDS: OnceLock<u32> = OnceLock::new();
    let kinds = *KINDS.get_or_init(|| {
        std::env::var("GRAPHICS_LAYER_TARGETS_TAKE_TURNS").ok().and_then(|value| value.parse().ok()).unwrap_or(15)
    });
    let bit = match kind {
        TargetKind::Colour => 1,
        TargetKind::ColourThatProgramsWriteToo => 2,
        TargetKind::WrittenByProgramsAlone => 4,
        TargetKind::Depth => 8,
    };
    let takes = kinds & bit != 0;
    // The heavier wait between dispatches, unless `GRAPHICS_LAYER_TURNS_HEAVY_WAIT=0`: to measure what it costs.
    static HEAVY_WAIT: OnceLock<bool> = OnceLock::new();
    if takes && *HEAVY_WAIT.get_or_init(|| std::env::var("GRAPHICS_LAYER_TURNS_HEAVY_WAIT").map_or(true, |value| value != "0")) {
        crate::pass::compute_run::TEXTURES_SHARE_MEMORY.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    takes
}

/// The file named by `GRAPHICS_LAYER_TARGETS_LIST`: a line for each texture of the kind the layer makes, with where
/// the game placed it, to see which of them share memory on the console.
fn list_of_the_targets() -> Option<&'static Mutex<std::fs::File>> {
    static LIST: OnceLock<Option<Mutex<std::fs::File>>> = OnceLock::new();
    LIST.get_or_init(|| std::fs::File::create(std::env::var_os("GRAPHICS_LAYER_TARGETS_LIST")?).ok().map(Mutex::new)).as_ref()
}

/// The game has just made `texture` with `given` handed in; `textures_of_the_game` has heard
/// of it. Nothing while the layer's are off.
///
/// # Safety
/// `texture` must be a live texture of sga the game's function has just made on this thread,
/// and `given` what the game handed that function, still alive.
pub unsafe fn a_texture_was_made(texture: ResourceObject, given: usize) {
    let Some(layer) = LAYER.get() else {
        return;
    };
    let places = &layer.places;
    // SAFETY: the caller's live texture and what was given with it; the table of sample counts
    // is in the mapped image the places were read from.
    let (described, how, sharers, object_of_the_device) = unsafe {
        let resource = read_resource(&places.resources, texture);
        let memory = read_texture_memory(&places.memory, texture);
        let facts = read_texture(&places.textures, texture);
        (
            target_texture_of_the_layer(
                &facts,
                SamplesOfATexel(sample_count(&places.samples, places.image_base, facts.sample_mode)),
                read_work_of_the_gpu(&places.origin, texture),
                memory,
            ),
            read_how_it_was_made(&places.origin, texture, &resource, memory, GivenWithATexture(given)),
            read_sharers(&places.sharers, texture),
            resource.object_of_the_host,
        )
    };
    let at = now();
    // SAFETY: a texture placed in memory has the object the device made for it.
    let said = (how == HowATextureWasMade::PlacedInMemoryGivenOrTaken).then(|| unsafe { said_of(ResourceObject(object_of_the_device)) });
    // Asked before the book of the textures is held: the book of the memory is never waited for with it.
    let on_its_memory = match (&described, &said) {
        (Ok((_, description)), Some(said)) => storage_for(description, said),
        _ => None,
    };
    let lies = said.and_then(|said| super::memory_of_the_game::where_a_byte_lies(said.address));
    // SAFETY: the game's live texture, as the caller says; its nodes are the game's and live as long as it.
    let stages = unsafe { crate::resources::texture_sharing::read_stages_in_a_pool(&places.sharers, texture) };
    // SAFETY: what the game handed the function, alive as the caller says.
    let memory_was_given = unsafe { crate::resources::texture_origin::read_memory_given(&places.origin, GivenWithATexture(given)) }.is_some();
    let kept_by_the_game = said.and_then(|said| crate::platform::resource_memory::memory_of(&said.description).ok());
    if let (Some(list), Ok((kind, description))) = (list_of_the_targets(), &described) {
        use std::io::Write;
        let line = format!("{kind:?} {how:?} {sharers:?} stages {stages:?} given {memory_was_given} kept {:?} at {:#x} lies {lies:?} said {:?} made {:?}\n", kept_by_the_game.map(|kept| kept.byte_count), said.map_or(0, |said| said.address), said.map(|said| said.description), description.making);
        let _ = list.lock().unwrap_or_else(PoisonError::into_inner).write_all(line.as_bytes());
    }
    let mut kept = layer.kept();
    kept.count(Counted::TexturesTheGameMade);
    let (kind, mut description) = match described {
        Ok(described) => described,
        Err(why) => return kept.count_as_not_made(texture, Counted::NotOfAKindTheLayerMakes(why)),
    };
    if let Some(storage) = on_its_memory {
        kept.count(Counted::InRows(storage.map(|_| ())));
        description.making.storage_mode = storage.unwrap_or(StorageMode::Private);
    }
    let lies_on_its_memory = !description.making.storage_mode.is_the_gpus_alone();
    if let (false, true, Some(stages)) = (lies_on_its_memory, memory_was_given, stages) {
        if takes_turns(kind) {
            description.making.storage_mode = StorageMode::AtAPlaceTheGameShares(PlaceTheGameShares {
                pool: u64::from(stages.pool) + 1,
                first_stage: u64::from(stages.first),
                last_stage: u64::from(stages.last),
            });
        }
    }
    let refused = if let Some(refused) = refused_for_its_memory(how) {
        Some(refused)
    } else {
        if let Some((before, _)) = kept.book.texture_of(texture) {
            super::views_of_target_textures::a_texture_goes(texture, before.texture);
        }
        match kept.book.a_texture_is_made(texture, &description, at) {
            Ok(made) => {
                kept.count(Counted::Made(kind));
                if !lies_on_its_memory && has_memory_of_its_own_where_the_games_shares(how, sharers) {
                    kept.count(Counted::SharesMemory(sharers));
                }
                TEXTURES.stands_for(texture, NAME, made.texture);
                drop(kept);
                if let Some(said) = said.filter(|_| !lies_on_its_memory) {
                    super::textures_the_cpu_reads::a_texture_stands(texture, kind, said);
                }
                return super::views_of_target_textures::a_texture_stands(object_of_the_device, texture);
            }
            Err(why) => Some((Counted::NotMade(why), NOT_MADE)),
        }
    };
    if let Some((counted, why)) = refused {
        kept.count_as_not_made(texture, counted);
        TEXTURES.is_refused_by(texture, NAME, why);
    }
}

/// The game is about to give `texture` back. Nothing while the layer's are off.
pub fn a_texture_is_given_back(texture: ResourceObject) {
    if let Some(layer) = LAYER.get() {
        let at = now();
        let mut kept = layer.kept();
        kept.not_made.remove(&texture.0);
        kept.seen_in_another_format.remove(&texture.0);
        if let Some((given_back, _)) = kept.book.texture_of(texture) {
            super::views_of_target_textures::a_texture_goes(texture, given_back.texture);
        }
        kept.book.a_texture_is_given_back(texture, at);
    }
}

/// Why the layer made no texture for the game's texture `texture`, by the row it was counted
/// in; nothing for one it made or never heard of.
pub(super) fn why_not_made(texture: ResourceObject) -> Option<&'static str> {
    LAYER.get()?.kept().not_made.get(&texture.0).copied()
}

/// Why a view of a texture shows programs nothing of the layer's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NotShownToPrograms {
    NotShown(NotShown),
    NoView(NoView),
}

impl NotShownToPrograms {
    pub fn in_words(self) -> String {
        match self {
            Self::NotShown(why) => why.in_words(),
            Self::NoView(why) => why.in_words().to_string(),
        }
    }
}

/// What a program finds through a view of `description` on `texture`, read or written: the
/// part of the layer's texture, and the texture or the view of it that shows that part.
pub(super) fn shown_to_programs(
    texture: ResourceObject,
    description: Option<&[u32; VIEW_WORD_COUNT]>,
    written: bool,
) -> Result<(ShownToPrograms, MadeTexture), NotShownToPrograms> {
    const OFF: NotShownToPrograms = NotShownToPrograms::NoView(NoView::NoTextureOfTheLayers);
    let mut kept = LAYER.get().ok_or(OFF)?.kept();
    let (_, of_the_texture) = kept.book.texture_of(texture).ok_or(OFF)?;
    let shown = view_for_programs(of_the_texture, description, written).map_err(NotShownToPrograms::NotShown)?;
    let made = kept
        .book
        .view_or_the_texture(texture, shown.view)
        .map_err(NotShownToPrograms::NoView)?;
    kept.is_seen_in(texture, shown.view.pixel_format);
    Ok((shown, made))
}

/// The GPU may have run more commits: the textures hidden before the lists that have now run
/// are let go, and those given back before them are hidden from programs.
pub fn commits_may_have_run() {
    let (Some(layer), Some(started)) = (LAYER.get(), started()) else {
        return;
    };
    let run = started.lists_run_by_now();
    let due = {
        let mut kept = layer.kept();
        kept.book.let_go_what_has_run(run);
        kept.book.due_to_be_hidden(run)
    };
    if due.is_nothing() {
        return;
    }
    super::views_of_target_textures::hide_the_views_of(due.textures());
    let at = now();
    layer.kept().book.is_hidden(due, at);
}

fn for_a_target(
    layer: &Layer,
    texture: ResourceObject,
    pixel_format: Result<TargetPixelFormat, NoTextureOfATarget>,
) -> Result<AttachedTexture, NoTextureOfATarget> {
    let mut kept = layer.kept();
    let whole = pixel_format.and_then(|pixel_format| {
        let handle = kept.book.whole_in(texture, pixel_format).map_err(NoTextureOfATarget::NoView)?;
        kept.is_seen_in(texture, pixel_format);
        Ok(AttachedTexture { handle, pixel_format })
    });
    whole.inspect_err(|why| {
        kept.count(Counted::NoTextureForATarget(*why));
        if *why == OFF {
            let row = kept.not_made.get(&texture.0).copied();
            kept.count(Counted::TargetOnATextureNotMade(row));
        }
    })
}

const OFF: NoTextureOfATarget = NoTextureOfATarget::NoView(NoView::NoTextureOfTheLayers);

/// The texture a pass attaches for the colour target `target`: the game's texture in the
/// format its view names. Which level and layers of it are drawn into is the pass's to say.
///
/// # Safety
/// `target` must be bound by a live context, so its view and its texture are alive.
pub unsafe fn texture_of_a_colour_target(target: &BoundTarget) -> Result<AttachedTexture, NoTextureOfATarget> {
    let layer = LAYER.get().ok_or(OFF)?;
    // SAFETY: the caller's live view on its live texture.
    let format = unsafe {
        let of_its_texture = read_texture(&layer.places.textures, target.resource).format;
        read_target_view_format(&layer.places.format_of_a_target_view, target.view, of_its_texture)
    };
    let pixel_format = pixel_format_of_a_colour_target(format)
        .map(TargetPixelFormat::Colour)
        .map_err(|_| NoTextureOfATarget::FormatOfTheView(format.0));
    for_a_target(layer, target.resource, pixel_format)
}

/// The texture a pass attaches for the depth target `target`: a depth texture is one
/// texture in one format, whatever format its views name.
pub fn texture_of_a_depth_target(target: &BoundTarget) -> Result<AttachedTexture, NoTextureOfATarget> {
    super::written_depth_planes::others_may_write(target.resource);
    let layer = LAYER.get().ok_or(OFF)?;
    let its_own = layer
        .kept()
        .book
        .texture_of(target.resource)
        .map(|(_, description)| description.pixel_format);
    for_a_target(layer, target.resource, its_own.ok_or(OFF))
}

/// What the handle `handle` of a list shows, for whoever copies out of it; nothing where it
/// is not a texture of this book's now.
/// The layer's texture for the game's texture `texture`, whole, and what it was made as;
/// nothing where the layer has none for it.
pub(super) fn made_for(
    texture: ResourceObject,
) -> Option<(
    graphics_layer_metal::render_pass::TextureHandle,
    graphics_layer_metal::target_texture::TargetTextureDescription,
)> {
    let kept = LAYER.get()?.kept();
    let (made, description) = kept.book.texture_of(texture)?;
    Some((made.texture, *description))
}

fn seen_by_a_handle(handle: graphics_layer_metal::render_pass::TextureHandle) -> Option<crate::target_textures::SeenByAHandle> {
    LAYER.get()?.kept().book.seen_by_its_handle(handle)
}

/// What the layer has made and refused so far; nothing while it is off.
/// The size, layers, levels and Metal's number of the format of the target texture `handle`
/// names, as words; nothing where it is not a texture of this book's now.
pub fn said_of_a_handle(handle: graphics_layer_metal::render_pass::TextureHandle) -> Option<String> {
    let kept = LAYER.get()?.kept();
    let of = kept.book.described_by_its_handle(handle)?;
    Some(format!(
        "{} x {}, {} layers, {} levels, Metal's format {}",
        of.width,
        of.height,
        of.layer_count,
        of.mip_count,
        of.pixel_format.metal_number()
    ))
}

pub fn report() -> Option<StageReport> {
    let kept = LAYER.get()?.kept();
    let book = kept.book.counts();
    let mut counts: Vec<(&'static str, u64)> = kept.counts.iter().map(|(counted, count)| (counted.name(), *count)).collect();
    for (what, [count, bytes]) in &kept.of_another_format {
        counts.push((count_name_kept_once(what.clone()), *count));
        counts.push((count_name_kept_once(format!("{what}: bytes of their texels")), *bytes));
    }
    counts.extend([
        ("standing now", book.standing),
        ("given back by the game", book.given_back),
        ("of them let go, their last lists having run", book.let_go),
        ("given back and waiting for their last lists", book.waiting_to_go),
        (
            "made again where the game never gave one back",
            book.made_again_without_a_giving_back,
        ),
        ("views made", book.views_made),
        ("views standing now", book.views_standing),
        ("bytes of the texels standing now", book.bytes_standing),
        ("the most bytes of texels standing at once", book.most_bytes_standing),
    ]);
    Some(StageReport {
        name: NAME.to_string(),
        counts,
        first_difference: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::present::{Picture, Pictures};
    use crate::resources::texture::{Format, SampleMode, TextureFacts, TextureKind};
    use crate::resources::texture_memory::TextureMemory;
    use crate::resources::texture_origin::WorkOfTheGpu;
    use graphics_layer_metal::render_pass::TextureHandle;

    /// The back buffer as the game's maker describes it (read in the one build; size and
    /// format as a run recorded them): of rows and columns, one level, one layer, one sample,
    /// format 28, a render target that programs write too, with an allocation of its own.
    fn back_buffer() -> (TextureFacts, WorkOfTheGpu, HowATextureWasMade) {
        let facts = TextureFacts {
            kind: TextureKind::Flat,
            kind_number: 1,
            format: Format(28),
            width: 2304,
            height: 1440,
            depth: 1,
            layer_count: 1,
            mip_count: 1,
            sample_mode: SampleMode(0),
            has_stencil_plane: false,
        };
        let work = WorkOfTheGpu {
            render_target: true,
            depth_target: false,
            written_by_programs: true,
        };
        (facts, work, HowATextureWasMade::WithAnAllocationOfItsOwn)
    }

    #[test]
    fn the_back_buffer_is_of_a_kind_the_layer_makes_and_the_present_gets_its_picture() {
        let (facts, work, how) = back_buffer();
        let (kind, description) =
            target_texture_of_the_layer(&facts, SamplesOfATexel(1), work, TextureMemory::OfTheGpu).expect("of a kind the layer makes");
        assert_eq!(kind, TargetKind::ColourThatProgramsWriteToo);
        assert_eq!([description.width, description.height], [2304, 1440]);
        assert!(refused_for_its_memory(how).is_none());
        // Whatever its sharers word holds: an allocation of its own is no other texture's.
        assert!(!has_memory_of_its_own_where_the_games_shares(how, Sharers::Count(2)));
        // Made, it is said to the book the present asks, under the object the present names.
        let (texture, object) = (ResourceObject(0x1000), 0x77);
        let textures = super::super::textures_of_the_game::TexturesOfTheGame::knowing(texture, object, [facts.width, facts.height]);
        assert!(textures.stands_for(texture, NAME, TextureHandle(9)));
        let picture = textures.picture_of(ResourceObject(object));
        assert_eq!(
            picture,
            Some(Picture {
                texture: TextureHandle(9),
                size: [2304, 1440]
            })
        );
    }

    #[test]
    fn a_texture_that_shares_its_memory_is_made_and_counted_and_memory_handed_in_ready_is_refused_by_name() {
        let placed = HowATextureWasMade::PlacedInMemoryGivenOrTaken;
        assert!(refused_for_its_memory(placed).is_none());
        assert!(!has_memory_of_its_own_where_the_games_shares(placed, Sharers::None));
        assert!(!has_memory_of_its_own_where_the_games_shares(placed, Sharers::NotAskedByTheGame));
        assert!(has_memory_of_its_own_where_the_games_shares(placed, Sharers::Count(2)));
        for how in [
            HowATextureWasMade::OnAReadyResourceOfTheHost,
            HowATextureWasMade::PlacedAtOnceInGivenMemory,
        ] {
            assert_eq!(refused_for_its_memory(how).map(|(_, why)| why), Some(NOT_PLACED));
        }
    }
}
