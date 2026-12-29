//! The bringing thread: a note at a time, the texture is described, made if it is new, and its
//! levels get tiles in one change. Levels that lie in rows are copied by the round's list out of
//! the game's own pages, which the game's calls leave alone until it has run; the hands untile
//! the others into staging meanwhile, several textures side by side. Then the one list with
//! every copy of the round is committed, and what the lists that have run were the last to use
//! is let go. What found no room waits and is tried again,
//! the coarsest levels first.
use super::held_for_the_games_lists::HeldForTheGamesLists;
use super::described::BYTES_COPIED_BY_THE_GPU;
use super::in_place::BroughtInPlace;
use super::*;
use crate::platform::start::started;
use graphics_layer_metal::streamed_texture_book::MayGo;
use std::sync::atomic::Ordering;

/// Why the levels of a note were not brought.
enum NotBrought {
    /// The device gave no room, no heap or no staging (the Metal side's rows say which): the
    /// note waits and is brought when something has been let go.
    TheDeviceGaveNoRoom,
    /// Their rows cannot be read out of the game's memory: they are never brought.
    TheirRowsAreNotRead(&'static str),
}

/// The rows of one note on their way into staging: read by any thread while `being_read`
/// names the texture.
struct Reading<'a> {
    places: &'a Places,
    texture: ResourceObject,
    described: Described,
    layout: LevelLayout,
    staging: RowsToFill,
}

impl Reading<'_> {
    fn read(self) -> Result<(), &'static str> {
        let mut read = Ok(());
        self.staging.fill(|level, staging| {
            // SAFETY: the texture was live with its memory when its view was written, and the
            // game's calls that end that (a swap-in, a drop, the giving back) wait while
            // `being_read` names it, which it does until this has returned.
            let this = unsafe { self.described.untile(self.places, self.texture, &self.layout, level, staging) };
            read = read.and(this);
        });
        read
    }
}

/// Who reads the rows of a note.
enum Rows<'a> {
    /// They were read inside the game's call.
    InStaging,
    ToBeRead(Reading<'a>),
    /// The round's list, out of the game's own pages.
    CopiedByTheList,
}

/// What a note got in `round`: tiles, staging and copies.
struct Planned<'a> {
    description: StreamedTextureDescription,
    memory_address: usize,
    byte_count: usize,
    rows: Rows<'a>,
}

/// Plans the levels of one note into `round`. Levels without rows are to be read out of the
/// game's memory: the caller has said that this texture is read.
fn plan<'a>(
    layer: &'a Layer,
    made: &mut StreamedTexturesMade,
    round: &mut Round,
    games_texture: usize,
    bringing: &Bringing,
    levels: Range<u32>,
) -> Result<Planned<'a>, NotBrought> {
    let to_bring = ToBring {
        levels,
        ..bringing.to_bring.clone()
    };
    if let Some(untiled) = &bringing.untiled {
        let (rows, bytes): (Vec<RowsOfALevel>, Vec<&Vec<u8>>) = untiled
            .levels
            .iter()
            .filter(|(rows, _)| to_bring.levels.contains(&rows.level))
            .map(|(rows, bytes)| (*rows, bytes))
            .unzip();
        let brought = made.bring(layer.maker, round, &to_bring, untiled.description, &rows, |staging| {
            let mut bytes = bytes.iter();
            staging.fill(|_, staging| staging.copy_from_slice(bytes.next().expect("as many as the rows")));
        });
        return brought
            .then(|| Planned {
                description: untiled.description,
                memory_address: 0,
                byte_count: rows.iter().map(RowsOfALevel::byte_count).sum(),
                rows: Rows::InStaging,
            })
            .ok_or(NotBrought::TheDeviceGaveNoRoom);
    }
    let texture = ResourceObject(games_texture);
    // SAFETY: as in `Reading::read`.
    let described = unsafe { Described::of(&layer.places, texture, layer.placed_in(texture)) }.map_err(NotBrought::TheirRowsAreNotRead)?;
    let layout = described.layout().map_err(NotBrought::TheirRowsAreNotRead)?;
    let rows = described.rows_of_levels(to_bring.levels.clone());
    let byte_count = rows.iter().map(RowsOfALevel::byte_count).sum();
    // SAFETY: as in `Reading::read`.
    let in_the_games_pages = unsafe { described.in_the_games_pages(&layer.places, texture, &layout, &rows, layer.parts_to_copy) };
    if let Some(boxes) = in_the_games_pages {
        if !made.bring_boxes(layer.maker, round, &to_bring, described.description, &boxes) {
            return Err(NotBrought::TheDeviceGaveNoRoom);
        }
        BYTES_COPIED_BY_THE_GPU.fetch_add(byte_count as u64, Ordering::Relaxed);
        return Ok(Planned {
            description: described.description,
            memory_address: described.memory_address,
            byte_count,
            rows: Rows::CopiedByTheList,
        });
    }
    let mut handed_out = None;
    if !made.bring(layer.maker, round, &to_bring, described.description, &rows, |staging| handed_out = Some(staging)) {
        return Err(NotBrought::TheDeviceGaveNoRoom);
    }
    Ok(Planned {
        description: described.description,
        memory_address: described.memory_address,
        byte_count,
        rows: handed_out.map_or(Rows::InStaging, |staging| {
            Rows::ToBeRead(Reading {
                places: &layer.places,
                texture,
                described,
                layout,
                staging,
            })
        }),
    })
}

/// A note of a round, in the order of the game's words, and the levels it brings.
struct Taken {
    note: Note,
    levels: Option<Range<u32>>,
    brought: Option<Brought>,
    /// When its rows were read, or why they were not. Written once, by the thread that read.
    read: OnceLock<Result<[Instant; 2], &'static str>>,
}

/// Takes the next note there is to bring or to show; `None` where nothing is noted.
fn take_a_note(layer: &Layer) -> Option<(Note, Option<Range<u32>>)> {
    let mut shared = layer.shared();
    loop {
        let note = shared.noted.pop_front()?;
        // Behind a note of its texture that waits for room: the order of the game's words is
        // the order of the entries.
        if shared
            .waiting_for_room
            .iter()
            .any(|waiting| waiting.games_texture == note.games_texture)
        {
            shared.waiting_for_room.push_back(note);
            continue;
        }
        let Some(bringing) = &note.bringing else {
            return Some((note, None));
        };
        // The view went back before its levels came: a later note says what it shows.
        let Some(levels) = shared.said.still_to_bring(&bringing.to_bring) else {
            shared.count("noted and left again before they were brought");
            continue;
        };
        if bringing.untiled.is_none() {
            shared.being_read.push(BeingRead {
                games_texture: note.games_texture,
                bytes: bringing.lie_in.clone(),
                by: ReadBy::AThread,
            });
        }
        return Some((note, Some(levels)));
    }
}

impl Layer {
    /// One reading of `games_texture` by a thread has ended.
    pub(super) fn has_read(&self, games_texture: usize) {
        let mut shared = self.shared();
        let by_a_thread = |read: &BeingRead| read.games_texture == games_texture && read.by == ReadBy::AThread;
        if let Some(place) = shared.being_read.iter().position(by_a_thread) {
            shared.being_read.swap_remove(place);
        }
        drop(shared);
        self.a_read_has_ended.notify_all();
    }

    /// The reading of `games_texture` that was to be a thread's is the next list's.
    fn is_read_by_the_next_list(&self, games_texture: usize) {
        let mut shared = self.shared();
        let by_a_thread = |read: &&mut BeingRead| read.games_texture == games_texture && read.by == ReadBy::AThread;
        if let Some(read) = shared.being_read.iter_mut().find(by_a_thread) {
            read.by = ReadBy::TheNextList;
        }
    }

    /// The round is over: what its list copies out of the game's pages is read until `list` has
    /// run, and not at all where the queue took none.
    fn the_next_list_is(&self, list: Option<ListNumber>) {
        let mut shared = self.shared();
        shared.being_read.retain_mut(|read| match (read.by, list) {
            (ReadBy::TheNextList, Some(list)) => {
                read.by = ReadBy::List(list);
                true
            }
            (ReadBy::TheNextList, None) => false,
            _ => true,
        });
        drop(shared);
        self.a_read_has_ended.notify_all();
    }
}

/// The threads that untile.
pub(super) fn hands() -> Result<rayon::ThreadPool, rayon::ThreadPoolBuildError> {
    rayon::ThreadPoolBuilder::new()
        .num_threads(HANDS)
        .thread_name(|number| format!("seams untiling {number}"))
        .build()
}

/// Takes the notes of a round, and gives each its tiles and staging in the order of the
/// game's words, while the hands read the rows of those that have theirs. Returns when all
/// are read.
fn take_and_read(layer: &Layer, made: &mut StreamedTexturesMade, round: &mut Round, hands: &rayon::ThreadPool) -> Vec<Taken> {
    let began = Instant::now();
    let mut taken_notes = Vec::new();
    let (tell, told) = std::sync::mpsc::channel();
    let mut planned_all = began;
    hands.in_place_scope(|scope| {
        for _ in 0..MOST_BRINGINGS_IN_A_ROUND {
            let Some((note, levels)) = take_a_note(layer) else { break };
            let taken = Instant::now();
            let mut brought = None;
            let read = OnceLock::new();
            if let (Some(bringing), Some(levels)) = (&note.bringing, &levels) {
                let is_read_now = bringing.untiled.is_none();
                let games_texture = note.games_texture;
                match plan(layer, made, round, games_texture, bringing, levels.clone()) {
                    Ok(planned) => {
                        let now = Instant::now();
                        brought = Some(Brought {
                            games_texture,
                            number: note.texture,
                            description: planned.description,
                            levels: levels.clone(),
                            memory_address: planned.memory_address,
                            byte_count: planned.byte_count,
                            written: note.written,
                            taken,
                            planned: now,
                            untiled: [now; 2],
                            committed: now,
                        });
                        match planned.rows {
                            Rows::ToBeRead(reading) => {
                                let (place, tell) = (taken_notes.len(), tell.clone());
                                scope.spawn(move |_| {
                                    let began = Instant::now();
                                    let read = reading.read().map(|()| [began, Instant::now()]);
                                    layer.has_read(games_texture);
                                    let _ = tell.send((place, read));
                                });
                            }
                            Rows::CopiedByTheList => {
                                layer.is_read_by_the_next_list(games_texture);
                                let _ = read.set(Ok([now; 2]));
                            }
                            Rows::InStaging => {
                                if is_read_now {
                                    layer.has_read(games_texture);
                                }
                                let _ = read.set(Ok([now; 2]));
                            }
                        }
                    }
                    Err(why) => {
                        if is_read_now {
                            layer.has_read(games_texture);
                        }
                        match why {
                            NotBrought::TheDeviceGaveNoRoom => {
                                // The entry before stands; the note is brought when something
                                // was let go.
                                let mut shared = layer.shared();
                                shared.count("not brought yet: the device gave no room, the note waits");
                                shared.waiting_for_room.push_back(note);
                                continue;
                            }
                            NotBrought::TheirRowsAreNotRead(why) => {
                                let _ = read.set(Err(why));
                            }
                        }
                    }
                }
            }
            taken_notes.push(Taken {
                note,
                levels,
                brought,
                read,
            });
        }
        planned_all = Instant::now();
    });
    drop(tell);
    for (place, read) in told {
        let _ = taken_notes[place].read.set(read);
    }
    if taken_notes.iter().any(|taken: &Taken| taken.brought.is_some()) {
        let mut shared = layer.shared();
        shared.planning.add(planned_all - began);
        shared.waited_for_the_hands.add(planned_all.elapsed());
    }
    taken_notes
}

/// One round of the bringing thread: the notes there are, up to a list's fill, one list for
/// them, and what the lists that have run let go.
pub(super) fn one_round(
    layer: &Layer,
    made: &mut StreamedTexturesMade,
    held: &mut HeldForTheGamesLists<MayGo>,
    hands: &rayon::ThreadPool,
) {
    let mut round = Round::default();
    let mut brought_in_this = Vec::new();
    for taken in take_and_read(layer, made, &mut round, hands) {
        let Taken {
            note,
            levels,
            brought,
            read,
        } = taken;
        match read.into_inner() {
            Some(Err(why)) => {
                // The entry before stands, and the book asks for the levels again at the next
                // view written from one of them.
                let mut shared = layer.shared();
                shared.count(why);
                if let (Some(bringing), Some(levels)) = (&note.bringing, &levels) {
                    shared.said.not_brought(&bringing.to_bring, levels);
                }
                continue;
            }
            Some(Ok(untiled)) => brought_in_this.extend(brought.map(|brought| Brought { untiled, ..brought })),
            None => {}
        }
        made.show(layer.maker, &mut round, note.texture, note.first_level);
    }
    let began = Instant::now();
    let written = made.commit(&layer.queue, layer.maker, round);
    layer.the_next_list_is(written.as_ref().map(|written| written.list));
    let committed = Instant::now();
    if let Some(written) = &written {
        for brought in &mut brought_in_this {
            brought.committed = committed;
        }
        let textures: Vec<(usize, u64)> = brought_in_this
            .iter()
            .map(|brought| (brought.games_texture, brought.number))
            .collect();
        {
            let mut shared = layer.shared();
            shared.said.written(written);
            shared.committing.add(committed - began);
            for brought in &brought_in_this {
                shared.from_a_rewrite_to_the_commit.add(committed - brought.written);
            }
            shared.not_shown.push_back((written.list, brought_in_this));
        }
        for (games_texture, number) in textures {
            layer.it_stands_once_brought(games_texture, number, || made.handle_of(number));
        }
    }
    let finished = layer.queue.finished_up_to();
    let may_go = {
        let mut shared = layer.shared();
        shared.being_read.retain(|read| !read.has_ended(finished));
        shared.said.lists_have_run(finished)
    };
    let may_go = match started() {
        Some(started) => held.hold_and_release(may_go, || started.queues.lists.moment(), started.lists_run_by_now()),
        // Without the layer's queues no list of the game's is recorded that could name them.
        None => may_go,
    };
    let behind_the_changes = made.let_go(
        &layer.queue,
        layer.maker,
        finished,
        may_go,
        &super::super::textures_in_the_heap::StreamedTexturesInTheHeap,
    );
    {
        let mut shared = layer.shared();
        shared.entries_were_changed_up_to(finished);
        // Tiles or a texture were let go, or a while has passed in which others may have:
        // what waits for room is brought next, the coarsest levels first.
        let something_was_let_go = behind_the_changes.is_some();
        if (something_was_let_go || shared.asked_for_room.elapsed() >= ASK_FOR_ROOM_AGAIN_AFTER) && !shared.waiting_for_room.is_empty() {
            shared.asked_for_room = Instant::now();
            let mut waiting: Vec<Note> = std::mem::take(&mut shared.waiting_for_room).into();
            waiting.sort_by_key(|note| std::cmp::Reverse(note.first_level));
            for note in waiting.into_iter().rev() {
                shared.noted.push_front(note);
            }
        }
        if let Some(written) = behind_the_changes {
            shared.said.written(&written);
        }
        shared.counts_of_the_bringing = made.counts();
        shared.counts_of_the_bringing.push((
            "let go by the book, held until the game's lists recorded by then have run",
            held.held_count(),
        ));
    }
}

/// Whether the device is there and gives what the layer is built on. Asked at the first
/// work, not at the start: the host has no device when the game starts. What is noted waits
/// as it is until then. A device that lacks something ends the layer's streamed textures:
/// what is noted is dropped and the reason stands in the report.
pub(super) fn the_device_serves(layer: &Layer) -> Option<bool> {
    if layer.shared().nothing_is_noted() {
        return None;
    }
    let Some((gives_pages_of_a_heap, tile_byte_count)) = layer.maker.tile_measures() else {
        layer.shared().count("rounds with something noted before the host had its device");
        return None;
    };
    let why = match what_the_device_lacks(gives_pages_of_a_heap, tile_byte_count) {
        None => return Some(true),
        Some(DeviceLacks::PagesOfAHeap) => "ENDED, VIEWS NOT NOTED: THE DEVICE GIVES NO PAGES OF A HEAP TO A TEXTURE",
        Some(DeviceLacks::TilesOfThePageSize { .. }) => "ENDED, VIEWS NOT NOTED: THE DEVICE HAS NO TILES OF THE LAYER'S PAGE SIZE",
    };
    let mut shared = layer.shared();
    shared.ended = Some(why);
    for _ in 0..shared.noted.len() {
        shared.count(why);
    }
    shared.noted.clear();
    Some(false)
}

impl Layer {
    /// Until `list` has run or something is noted, whichever is first.
    fn rest_until_run_or_noted(&self, list: ListNumber) {
        while self.queue.finished_up_to() < list {
            let shared = self.shared();
            if !shared.nothing_is_noted() {
                return;
            }
            drop(
                self.something_is_noted
                    .wait_timeout(shared, LOOK_WHETHER_A_LIST_HAS_RUN_AFTER)
                    .unwrap_or_else(PoisonError::into_inner),
            );
        }
    }
}

/// The bringing thread: round after round, resting where nothing is noted. No round before
/// the device is there, so a check that hears the rounds counts none of that time.
pub(super) fn bring_forever(layer: &'static Layer, hands: &rayon::ThreadPool) {
    let mut made = StreamedTexturesMade::new(tiles_in_a_heap(), HEAP_BYTE_COUNT);
    let mut held = HeldForTheGamesLists::default();
    let mut in_place = BroughtInPlace::default();
    let mut the_device_is_there = false;
    loop {
        match the_device_is_there.then_some(true).or_else(|| the_device_serves(layer)) {
            Some(true) => {
                the_device_is_there = true;
                in_place.one_round(layer);
                one_round(layer, &mut made, &mut held, hands);
            }
            Some(false) => return,
            None => {}
        }
        let nothing_is_noted = layer.shared().nothing_is_noted();
        let waited_for = [made.list_the_entries_wait_for(), in_place.list_the_entries_wait_for()];
        match waited_for.into_iter().flatten().min() {
            // Entries wait for a list: that it has run ends the wait, and so does a view the
            // game writes meanwhile.
            Some(list) if nothing_is_noted => layer.rest_until_run_or_noted(list),
            Some(_) => {}
            None => {
                let shared = layer.shared();
                if shared.nothing_is_noted() || !the_device_is_there {
                    // Somebody may wait for what is held (`pages_the_gpu_reads`).
                    let rest = if in_place.holds_something() { REST_WITH_PAGES_HELD } else { REST_WITHOUT_NOTES };
                    drop(
                        layer
                            .something_is_noted
                            .wait_timeout(shared, rest)
                            .unwrap_or_else(PoisonError::into_inner),
                    );
                }
            }
        }
    }
}

pub(super) fn tiles_in_a_heap() -> u32 {
    (HEAP_BYTE_COUNT / (u64::from(STREAMED_TEXTURE_PAGE_SIZE.kibibyte_count()) << 10)) as u32
}
