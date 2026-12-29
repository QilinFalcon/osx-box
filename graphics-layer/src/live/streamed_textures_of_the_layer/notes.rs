//! What the game's calls tell, in the game's own call: a view built or written from a level, a
//! view written as "nothing", memory about to change, a texture given back. A call changes the
//! book and notes the levels to bring; it reads a few words of the texture and takes the one
//! lock, which is held for no work of the device.
//!
//! The game's memory is read later than the call that noted it, so the calls that change that
//! memory first settle the notes of their texture: they wait while the bringing thread reads
//! that very texture, and untile what is still noted themselves before the game goes on.
use super::*;

thread_local! {
    /// The texture of the game's whose view this thread is building, where it is the layer's.
    pub(super) static VIEW_BEING_BUILT: Cell<Option<usize>> = const { Cell::new(None) };
}

impl Layer {
    /// Waits until nothing that is `meant` is read, by the bringing thread or by a list. That a
    /// list has run is asked here, of the queue: the bringing thread may be at the next round.
    fn with_no_read(&self, meant: impl Fn(&BeingRead) -> bool) -> MutexGuard<'_, Shared> {
        let mut shared = self.shared();
        let first_read = |shared: &Shared| {
            let finished = self.queue.finished_up_to();
            shared.being_read.iter().find(|read| meant(read) && !read.has_ended(finished)).map(|read| read.by)
        };
        let Some(by) = first_read(&shared) else { return shared };
        shared.count(match by {
            ReadBy::AThread => "the game's call waited: the bringing thread was reading its texture",
            ReadBy::TheNextList | ReadBy::List(_) => "the game's call waited: the GPU had not yet copied its texture",
        });
        let began = Instant::now();
        while first_read(&shared).is_some() {
            (shared, _) = self
                .a_read_has_ended
                .wait_timeout(shared, LOOK_WHETHER_A_LIST_HAS_RUN_AFTER)
                .unwrap_or_else(PoisonError::into_inner);
        }
        shared.waited_for_the_bringing.add(began.elapsed());
        shared
    }

    /// The game has made `texture` with `given` handed in. A texture nothing on the GPU
    /// writes, placed in memory, keeps no address of that memory: it is kept here, for the
    /// building of its view. The memory is what was handed in; where sga took the memory
    /// itself, it is where the device was asked to place the texture's object
    /// (`last_placed`, what the device placed last on this thread). Whatever stood at the
    /// texture's address before is forgotten. Returns what it was, for a count.
    ///
    /// # Safety
    /// `texture` must be a live texture of sga the game has just made, and `given` what the
    /// game handed its maker, still alive.
    pub(super) unsafe fn a_texture_was_made(
        &self,
        texture: ResourceObject,
        given: GivenWithATexture,
        last_placed: Option<PlacedByTheDevice>,
    ) -> Option<&'static str> {
        let places = &self.places;
        // SAFETY: passed on from the caller.
        let (facts, work, how, handed_in) = unsafe {
            let facts = read_resource(&places.resources, texture);
            let memory = read_texture_memory(&places.memories, texture);
            (
                facts,
                read_work_of_the_gpu(&places.origins, texture),
                read_how_it_was_made(&places.origins, texture, &facts, memory, given),
                read_memory_given(&places.origins, given),
            )
        };
        let placed_for_the_cpus_bytes =
            how == HowATextureWasMade::PlacedInMemoryGivenOrTaken && work == WorkOfTheGpu::default() && facts.memory_address == 0;
        let told_by_the_device = last_placed
            .filter(|placed| placed.object != 0 && placed.object == facts.object_of_the_host)
            .map(|placed| placed.address);
        let kept = handed_in.or(told_by_the_device).filter(|_| placed_for_the_cpus_bytes);
        let mut placed = self.placed_at_their_making();
        match kept {
            Some(memory) => placed.insert(texture.0, memory),
            None => placed.remove(&texture.0),
        };
        placed_for_the_cpus_bytes.then_some(match (kept, handed_in) {
            (Some(_), Some(_)) => "made: placed in memory handed in, nothing on the GPU writes it: the layer's at its view",
            (Some(_), None) => "made: placed in memory sga took, where the device was asked to place it: the layer's at its view",
            (None, _) => {
                "MADE: PLACED IN MEMORY SGA TOOK, NOTHING ON THE GPU WRITES IT: NOBODY'S, the device did not say where it placed it"
            }
        })
    }

    /// The game is about to build the view `view` of `texture`, which it has just made. A
    /// texture whose bytes lie in the game's memory (one that is only an address, or placed
    /// in memory handed in) and that the GPU does not write is whole from now on:
    /// it is the layer's from its first level, as a streamed texture is from the level its
    /// view is written from. Returns what it was, for a count.
    ///
    /// TAKEN, NOT READ: that the view a texture is built with shows it from its first level.
    ///
    /// # Safety
    /// `texture` must be a live texture of sga the game has made, with its memory.
    pub(super) unsafe fn a_view_is_about_to_be_built(&self, texture: ResourceObject, view: usize) -> &'static str {
        let places = &self.places;
        // SAFETY: passed on from the caller.
        let (is_its_own, facts, memory, work) = unsafe {
            (
                is_the_view_of(&places.views, texture, view),
                read_resource(&places.resources, texture),
                read_texture_memory(&places.memories, texture),
                read_work_of_the_gpu(&places.origins, texture),
            )
        };
        if !is_its_own {
            // Such a view has a record of its own, which is nobody's: this owner shows a
            // texture through the one view the texture keeps.
            return match (work != WorkOfTheGpu::default(), self.shared().named.contains(&texture.0)) {
                (true, _) => "view built: not the view the texture keeps, of a texture the GPU writes",
                (false, true) => "VIEW BUILT: NOT THE VIEW THE TEXTURE KEEPS, OF A STREAMED TEXTURE OF THE LAYER'S: its record is nobody's",
                (false, false) => "view built: not the view the texture keeps, of a texture the layer has none for",
            };
        }
        let placed_in = self.placed_in(texture);
        if facts.memory_address == 0 && placed_in.is_none() {
            return "view built: of a texture without memory the layer knows";
        }
        if work != WorkOfTheGpu::default() {
            return "view built: of a texture the GPU writes";
        }
        // SAFETY: passed on from the caller. Nothing was handed in that this could read: a
        // texture on a ready resource of the host has an object and is not taken below.
        let how = unsafe { read_how_it_was_made(&places.origins, texture, &facts, memory, GivenWithATexture(0)) };
        let its_bytes_lie_in_the_games_memory = match how {
            HowATextureWasMade::OnlyAnAddress | HowATextureWasMade::PlacedAtOnceInGivenMemory => true,
            HowATextureWasMade::PlacedInMemoryGivenOrTaken => placed_in.is_some(),
            _ => false,
        };
        if !its_bytes_lie_in_the_games_memory {
            return "view built: of a texture without bytes of the game's";
        }
        // One the game made where another stood that nobody gave back: the one before goes,
        // when the lists that read it have run, as if it had been given back now.
        let stood_there = self.shared().named.contains(&texture.0);
        if stood_there {
            self.a_texture_is_given_back(texture);
            self.shared()
                .count("A TEXTURE MADE WHERE ONE STOOD THAT NOBODY GAVE BACK: the one before is let go");
        }
        {
            let mut shared = self.shared();
            shared.named.insert(texture.0);
            shared.whole_from_their_view.insert(texture.0);
        }
        // Where the texture has an object a copy or the present can ask for it. Its levels
        // have their tiles only once they are brought, so no list of another's can name it
        // before (`it_stands_once_brought`); a copy waits for that (`wait_until_it_stands`).
        super::super::textures_of_the_game::TEXTURES.is_refused_by(texture, super::super::textures_in_the_heap::STREAMED, NOT_BROUGHT_YET);
        VIEW_BEING_BUILT.with(|being_built| being_built.set(Some(texture.0)));
        // SAFETY: passed on from the caller.
        unsafe { self.a_view_is_written_from(texture, 0, false) };
        "view built: of a texture whose bytes lie in the game's memory, whole from then on"
    }

    /// The game has built the view: the record it made is that view's.
    ///
    /// # Safety
    /// `texture` must be the live texture whose view was built.
    pub(super) unsafe fn a_view_is_built(&self, texture: ResourceObject) {
        if VIEW_BEING_BUILT.with(Cell::take) != Some(texture.0) {
            return;
        }
        // SAFETY: passed on from the caller.
        if let Some(record) = unsafe { record_of_the_view(&self.places.views, texture) } {
            self.shared().records.is_written(record, texture.0);
        }
    }

    /// With `the_view_has_its_record` false the view is being built: its record is noted when
    /// the game has made it.
    pub(super) unsafe fn a_view_is_written_from(&self, texture: ResourceObject, first_level: u32, the_view_has_its_record: bool) {
        let mut shared = self.shared();
        if !shared.named.contains(&texture.0) {
            return;
        }
        // SAFETY: passed on from the caller: the texture is live, and the view it keeps.
        if let Some(record) = the_view_has_its_record
            .then(|| unsafe { record_of_the_view(&self.places.views, texture) })
            .flatten()
        {
            shared.records.is_written(record, texture.0);
        }
        if let Some(why) = shared.ended {
            return shared.count(why);
        }
        let games_texture = texture.0 as u64;
        let was_in_place = shared.in_place.has(texture.0);
        // SAFETY: passed on from the caller. Asked for a texture the layer has none for, and for
        // one that lies in the game's pages, which may be others now.
        let described = (was_in_place || !shared.said.has(games_texture)).then(|| unsafe { Described::of(&self.places, texture, self.placed_in(texture)) });
        let described = match described.transpose() {
            Ok(described) => described,
            Err(why) => return shared.count(why),
        };
        if let Some(described) = described.filter(|described| described.is_in_tiles) {
            // The size the game keeps at a texture is of its last step alone where each step is a whole
            // set (1443c4cd9), so whether all levels are there is asked of the book of the pages.
            let number = shared.said.number_without_a_life(games_texture);
            shared.in_place.is_written_from(texture.0, number, described, first_level);
            return self.something_is_noted.notify_one();
        }
        if was_in_place {
            return shared.count("NOT SHOWN: A TEXTURE THAT LAY IN TILES, WITH OTHER BYTES");
        }
        if let Some(row) = described.and_then(|described| described.row_of_layers) {
            shared.count(row);
        }
        let whole = || {
            described
                .expect("asked only where the layer has no texture, and described then")
                .whole()
        };
        let to_bring = shared.said.view_written_from(games_texture, first_level, whole);
        // SAFETY: passed on from the caller.
        let bringing = to_bring.map(|to_bring| unsafe { self.bringing(texture, to_bring) });
        self.note(shared, texture, Some(first_level), bringing);
    }

    /// What is to be brought of `texture`, with where it lies now.
    ///
    /// # Safety
    /// `texture` must be a live texture of sga.
    unsafe fn bringing(&self, texture: ResourceObject, to_bring: ToBring) -> Bringing {
        // SAFETY: passed on from the caller.
        let described = unsafe { Described::of(&self.places, texture, self.placed_in(texture)) };
        Bringing {
            // One that cannot be described is not read either.
            lie_in: described.map_or(0..0, |described| described.bytes_read_for(&to_bring.levels)),
            to_bring,
            untiled: None,
        }
    }

    /// Notes what the view of `texture` shows from now on, if the layer has a texture for it.
    pub(super) fn note(
        &self,
        mut shared: MutexGuard<'_, Shared>,
        texture: ResourceObject,
        first_level: Option<u32>,
        bringing: Option<Bringing>,
    ) {
        let Some(number) = shared.said.number_of(texture.0 as u64) else {
            return;
        };
        shared.noted.push_back(Note {
            games_texture: texture.0,
            texture: number,
            first_level,
            written: Instant::now(),
            bringing,
        });
        self.something_is_noted.notify_one();
    }

    /// The CPU may have written the memory of `texture` since its levels were brought: the
    /// levels the layer holds of it are noted again. Whether it is a texture of the layer's.
    pub(super) fn the_cpu_may_have_written(&self, texture: ResourceObject) -> bool {
        let shared = self.shared();
        if !shared.named.contains(&texture.0) {
            return false;
        }
        let Some((to_bring, shown_from)) = shared.said.bytes_changed(texture.0 as u64) else {
            // Nothing of it is brought yet, or it shows nothing: what is brought later is
            // read later.
            return true;
        };
        // SAFETY: a texture the layer has is live until the game gives it back, which takes
        // the lock held here.
        let bringing = unsafe { self.bringing(texture, to_bring) };
        self.note(shared, texture, Some(shown_from), Some(bringing));
        true
    }

    pub(super) fn a_view_is_written_as_nothing(&self, texture: ResourceObject) {
        let mut shared = self.shared();
        if shared.in_place.has(texture.0) {
            shared.in_place.is_written_as_nothing(texture.0);
            return self.something_is_noted.notify_one();
        }
        shared.said.view_written_as_nothing(texture.0 as u64);
        self.note(shared, texture, None, None);
    }

    /// # Safety
    /// `texture` must be a live texture of sga whose memory is as the last view-writing call
    /// found it.
    pub(super) unsafe fn the_memory_of_a_texture_is_about_to_change(&self, texture: ResourceObject) {
        let shared = self.with_no_read(|read| read.games_texture == texture.0);
        // SAFETY: passed on from the caller.
        unsafe { self.settle(shared, |games_texture, _| games_texture == texture.0) }
    }

    /// The game takes `bytes` of its memory away when its call returns. It does so with
    /// textures it never gave back, so what is read out of them is asked by its bytes.
    pub(super) fn memory_is_taken_away(&self, bytes: &Range<usize>) {
        let shared = self.with_no_read(|read| meet(&read.bytes, bytes));
        // SAFETY: the textures noted are live: the game's giving back takes their notes out,
        // and memory they themselves stand in goes no earlier than this call returns.
        unsafe { self.settle(shared, |_, lie_in| meet(lie_in, bytes)) }
    }

    /// Untiles now what is noted and not brought yet, of the textures and the bytes `meant`.
    ///
    /// # Safety
    /// Those textures must be live textures of sga, with their memory as when they were noted.
    unsafe fn settle(&self, mut shared: MutexGuard<'_, Shared>, meant: impl Fn(usize, &Range<usize>) -> bool) {
        let Shared {
            said,
            noted,
            waiting_for_room,
            counts,
            untiled_in_the_call: spent,
            ..
        } = &mut *shared;
        let mut settle = |note: &mut Note| {
            let Some(bringing) = note.bringing.as_mut().filter(|bringing| bringing.untiled.is_none()) else {
                return true;
            };
            if !meant(note.games_texture, &bringing.lie_in) {
                return true;
            }
            let texture = ResourceObject(note.games_texture);
            let Some(levels) = said.still_to_bring(&bringing.to_bring) else {
                return false;
            };
            let began = Instant::now();
            // SAFETY: passed on from the caller.
            bringing.untiled = unsafe { untiled_in_the_call(&self.places, texture, self.placed_in(texture), levels.clone()) };
            spent.add(began.elapsed());
            let what = match bringing.untiled {
                Some(_) => "untiled inside the game's call: the game came back for the texture first",
                None => {
                    // The note goes with its levels: the book asks for them again at the next
                    // view written from one of them.
                    said.not_brought(&bringing.to_bring, &levels);
                    "NOT BROUGHT: LEVELS NOT UNTILED INSIDE THE GAME'S CALL"
                }
            };
            *counts.entry(what).or_default() += 1;
            bringing.untiled.is_some()
        };
        noted.retain_mut(&mut settle);
        waiting_for_room.retain_mut(&mut settle);
    }

    pub(super) fn a_texture_is_given_back(&self, texture: ResourceObject) {
        let mut shared = self.with_no_read(|read| read.games_texture == texture.0);
        self.placed_at_their_making().remove(&texture.0);
        shared.whole_from_their_view.remove(&texture.0);
        shared.standing.remove(&texture.0);
        if shared.named.remove(&texture.0) {
            shared.records.is_given_back(texture.0);
            shared.noted.retain(|note| note.games_texture != texture.0);
            shared.waiting_for_room.retain(|note| note.games_texture != texture.0);
            shared.said.given_back(texture.0 as u64);
            shared.in_place.is_given_back(texture.0);
            self.something_is_noted.notify_one();
        }
    }
}

impl Layer {
    /// A committed list has brought every level of the layer's texture `number` for the
    /// game's `texture`, or the game's pages are mapped as all of them.
    /// Where that texture is whole from its view and still the same one, it is said as standing
    /// with `handle`: its levels have their tiles for whatever is committed from now on, and they
    /// keep them until the game gives the texture back.
    pub(super) fn it_stands_once_brought(&self, texture: usize, number: u64, handle: impl FnOnce() -> Option<TextureHandle>) {
        let mut shared = self.shared();
        let the_same_one = shared.said.number_of(texture as u64) == Some(number);
        if !the_same_one || !shared.whole_from_their_view.contains(&texture) || shared.standing.contains(&texture) {
            return;
        }
        let Some(handle) = handle() else { return };
        // Said under the lock: a giving back of the game's waits behind it.
        if (self.says_it_stands)(ResourceObject(texture), handle) {
            shared.standing.insert(texture);
            shared.count("whole from their view and brought: said as standing, a copy can name them");
            self.a_texture_stands.notify_all();
        }
    }

    /// Waits until the texture whole from its view stands, at most `at_most`. Whether it
    /// stands.
    pub(super) fn wait_until_it_stands(&self, texture: ResourceObject, at_most: Duration) -> bool {
        let shared = self.shared();
        if !shared.whole_from_their_view.contains(&texture.0) {
            return false;
        }
        let began = Instant::now();
        let (mut shared, _) = self
            .a_texture_stands
            .wait_timeout_while(shared, at_most, |shared| {
                shared.whole_from_their_view.contains(&texture.0) && !shared.standing.contains(&texture.0)
            })
            .unwrap_or_else(PoisonError::into_inner);
        let stands = shared.standing.contains(&texture.0);
        shared.waited_for_a_texture_to_stand.add(began.elapsed());
        shared.count(match stands {
            true => "a copy asked for a texture whole from its view: it stood, or the copy waited until it did",
            false => "A COPY ASKED FOR A TEXTURE WHOLE FROM ITS VIEW THAT DID NOT COME TO STAND IN TIME: the copy is not made",
        });
        stands
    }
}

/// Why a texture with bytes of the game's memory is refused to a copy and to the present
/// until its levels are brought.
pub const NOT_BROUGHT_YET: &str = "REFUSED: A TEXTURE WITH BYTES OF THE GAME'S MEMORY, whose levels have tiles only as they are brought";

/// How long a copy of the game's waits for the bringing thread to bring a texture it names.
/// NOT MEASURED: a round of the bringing thread untiles and commits one list.
const A_COPY_WAITS_AT_MOST: Duration = Duration::from_millis(250);

/// A copy of the game's names `texture`, which was refused as not brought yet: waits for the
/// bringing thread, on the game's thread. Whether it stands now.
pub fn wait_until_it_stands(texture: ResourceObject) -> bool {
    LAYER
        .get()
        .is_some_and(|layer| layer.wait_until_it_stands(texture, A_COPY_WAITS_AT_MOST))
}

/// A take-in or a swap-in of the game's names `texture`. Nothing while this is off.
pub fn a_texture_is_named(texture: ResourceObject) {
    if let Some(layer) = LAYER.get() {
        layer.shared().named.insert(texture.0);
    }
}

/// The game is about to build the view of a texture it has made; what the texture was, for a
/// count (`Layer::a_view_is_about_to_be_built`).
///
/// # Safety
/// `texture` must be a live texture of sga the game has made.
pub unsafe fn a_view_is_about_to_be_built(texture: ResourceObject, view: usize) -> &'static str {
    match LAYER.get() {
        // SAFETY: passed on from the caller.
        Some(layer) => unsafe { layer.a_view_is_about_to_be_built(texture, view) },
        None => "view built: while the streamed textures of the layer are off",
    }
}

/// The game has built the view of `texture`.
///
/// # Safety
/// `texture` must be the live texture whose view was built.
pub unsafe fn a_view_is_built(texture: ResourceObject) {
    if let Some(layer) = LAYER.get() {
        // SAFETY: passed on from the caller.
        unsafe { layer.a_view_is_built(texture) }
    }
}

/// The game is about to write the view of `texture` from `first_level`. Nothing while this
/// is off, and for a texture no take-in or swap-in named.
///
/// # Safety
/// `texture` must be a live texture of sga.
pub unsafe fn a_view_is_written_from(texture: ResourceObject, first_level: u32) {
    if let Some(layer) = LAYER.get() {
        // SAFETY: passed on from the caller.
        unsafe { layer.a_view_is_written_from(texture, first_level, true) }
    }
}

/// The game's lock of `texture` for the CPU ended: its memory may hold other bytes than were
/// brought. Whether the texture is one of the layer's, whose levels are then brought again.
pub fn the_cpu_may_have_written(texture: ResourceObject) -> bool {
    LAYER.get().is_some_and(|layer| layer.the_cpu_may_have_written(texture))
}

/// Whether `texture` is one of the game's the layer has taken.
pub fn is_a_texture_of_the_layers(texture: ResourceObject) -> bool {
    LAYER.get().is_some_and(|layer| layer.shared().named.contains(&texture.0))
}

/// The game is about to write the record for "nothing" into the view of `texture`.
pub fn a_view_is_written_as_nothing(texture: ResourceObject) {
    if let Some(layer) = LAYER.get() {
        layer.a_view_is_written_as_nothing(texture);
    }
}

/// The game is about to swap levels of `texture` in or to drop levels of it: its memory may
/// be another, or freed in part, when the call returns. What is noted of it and not brought
/// yet is read now.
///
/// # Safety
/// `texture` must be a live texture of sga whose memory is as the last view-writing call
/// found it.
pub unsafe fn the_memory_of_a_texture_is_about_to_change(texture: ResourceObject) {
    if let Some(layer) = LAYER.get() {
        // SAFETY: passed on from the caller.
        unsafe { layer.the_memory_of_a_texture_is_about_to_change(texture) }
    }
}

/// The game takes these bytes of its memory away; told before they go, inside its call.
pub fn memory_is_taken_away(bytes: BytesOfTheGame) {
    if let Some(layer) = LAYER.get() {
        let first = bytes.address as usize;
        layer.memory_is_taken_away(&(first..first + bytes.byte_count as usize));
    }
}

/// The game gives `texture` back. Nothing while this is off.
pub fn a_texture_is_given_back(texture: ResourceObject) {
    if let Some(layer) = LAYER.get() {
        layer.a_texture_is_given_back(texture);
    }
}

/// An object the device made placed in memory: the word the game's resource holds for it,
/// and the address the device was asked to place it at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlacedByTheDevice {
    pub object: usize,
    pub address: usize,
}

thread_local! {
    /// sga's maker of a texture asks the device and returns on one thread, so the last
    /// placing of the thread is the texture's if the object is.
    static LAST_PLACED_ON_THIS_THREAD: std::cell::Cell<Option<PlacedByTheDevice>> = const { std::cell::Cell::new(None) };
}

/// The device's method that makes a resource placed in memory has made one. Told by whoever
/// answers that method, on the thread of the call, after the object stands. sga keeps the
/// address of such a texture nowhere, and passes it to nobody else where it took the memory
/// itself (read in its maker of textures, one build).
pub fn the_device_placed(placed: PlacedByTheDevice) {
    LAST_PLACED_ON_THIS_THREAD.set(Some(placed));
}

/// The game has made `texture` with `given` handed in.
///
/// # Safety
/// `texture` must be a live texture of sga the game has just made, and `given` what the game
/// handed its maker, still alive.
pub unsafe fn a_texture_was_made(texture: ResourceObject, given: usize) {
    // Taken: what was placed before this texture's making is not this texture's.
    let last_placed = LAST_PLACED_ON_THIS_THREAD.take();
    let Some(layer) = LAYER.get() else { return };
    // SAFETY: passed on from the caller.
    if let Some(what) = unsafe { layer.a_texture_was_made(texture, GivenWithATexture(given), last_placed) } {
        layer.shared().count(what);
    }
}

/// # Safety
/// As `the_memory_of_a_texture_is_about_to_change`.
pub(super) unsafe fn untiled_in_the_call(
    places: &Places,
    texture: ResourceObject,
    placed_in: Option<usize>,
    levels: Range<u32>,
) -> Option<Untiled> {
    // SAFETY: passed on from the caller.
    let described = unsafe { Described::of(places, texture, placed_in) }.ok()?;
    let layout = described.layout().ok()?;
    let levels = described
        .rows_of_levels(levels)
        .into_iter()
        .map(|rows| {
            let mut bytes = vec![0; rows.byte_count()];
            // SAFETY: passed on from the caller.
            unsafe { described.untile(places, texture, &layout, &rows, &mut bytes) }.ok()?;
            Some((rows, bytes))
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Untiled {
        description: described.description,
        levels,
    })
}

/// Whose texture the view written into the record at `record` is on, for whoever shows the
/// layer's textures: the layer's number of it, or nothing where it is not the layer's. Counted
/// by what it was.
pub fn texture_of_the_record(record: u64) -> Option<u64> {
    texture_of_the_record_with(LAYER.get()?, record)
}

pub(super) fn texture_of_the_record_with(layer: &Layer, record: u64) -> Option<u64> {
    let mut shared = layer.shared();
    // A record the game has made while it builds the view of a texture of the layer's, on
    // this thread, is that view's.
    if let Some(being_built) = VIEW_BEING_BUILT.with(Cell::get) {
        if shared.records.texture_at(record).is_none() {
            shared.records.is_written(record, being_built);
        }
    }
    let number = shared.records.texture_at(record).map(|texture| shared.said.number_of(texture as u64));
    shared.count(match number {
        Some(Some(_)) => "records the host asked of: a texture of the layer's",
        Some(None) => "RECORDS THE HOST ASKED OF: A STREAMED TEXTURE THE LAYER HAS NOT, THE HOST MAKES ITS OWN",
        None => "records the host asked of: no streamed texture's",
    });
    number.flatten()
}
