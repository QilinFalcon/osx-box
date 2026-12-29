//! The game's copy function answered whole: the game's own function is not run, and nothing
//! of a copy reaches a list of the device.
//!
//! What the game's function does (`copy_body`, read whole in the one build; nothing of it ran
//! against this), and who does it here:
//!
//! - **It opens a list** where the context has none, with the game's opener, and **sends the
//!   barriers the context has gathered**, with the game's sender. Both are called here as the
//!   function calls them, on the list block it was given (`super::games_context`).
//! - **It asks the list for the copy.** Here the copy is a list of the layer's, put at this
//!   point of the game's open list (`PlaceInAList::put`), behind what this thread still holds
//!   for it.
//! - **For bytes out of the CPU's memory it stages them**: in scratch of the context, given
//!   back when the function returns, or above a size in a buffer made, locked and destroyed
//!   for the one call. Here the bytes go into a buffer of the layer's own, which is given
//!   back once every list recorded by then has run.
//! - **It asks the game's function for the place of a part** of every texture. That function
//!   is called here too, for a side in plain memory; what it does beside filling its record
//!   (a store of layouts of the game's, the console's layout library) is in the README.
//! - It writes no state into the context and keeps no count.
//!
//! By what the two sides are:
//!
//! | The game asks | Made here as |
//! |---|---|
//! | texture to texture, one format or two | the layer's list of it (`pass::copy_host`), the textures from `textures_of_the_game` |
//! | buffer to buffer | one copy between the buffers the book of the game's memory holds |
//! | memory of the CPU to a buffer | the bytes in a buffer of the layer's own, one copy from there |
//! | a texture in plain memory for the CPU on one side | one copy for each part between the texture of the GPU and a buffer of the layer's own. Rows that go into the texture are put into that buffer here, as bytes of the CPU's memory are for a buffer. Rows that come out of it are written into the game's memory once the list has run (`super::rows_read_back`). Where the rows lie the game's own function says (`resources::copy_part_place`), called as the copy function calls it |
//! | memory of the CPU to a texture | NOT MADE: asked nowhere in the drives so far |
//!
//! A copy that is not made is counted by its reason. The game's function is run in no case.
//!
//! The seam of the copy leads here and nowhere else (`super::copy_function`). It needs the
//! layer's own queues (`platform::start`): without them a list recorded here has nowhere to run.
use super::answering::LocatedGame;
use super::games_context::{GamesContext, NotOwn};
use super::given_back_after_lists::GivenBackAfterLists;
use super::rows_read_back::{GoesTo, RowsToWrite, TexelsInTheBytes};
use crate::pass::bound::ResourceObject;
use crate::pass::copy_host::{SideOfACopy, list_of_a_copy};
use crate::pass::host::{BytesOfTheGame, ListObject};
use crate::platform::place_in_a_list::PlaceInAList;
use crate::platform::start::started;
use crate::report::StageReport;
use crate::resources::copy_part_place::{CopyPartPlaces, RowsLie, read_rows};
use crate::resources::places::PlacesError;
use crate::resources::row_copy::{RowsAre, RowsOfTheGame, command_of_a_part, parts_with_rows};
use crate::resources::texture_copy::CopiedTexture;
use crate::sga::ContextKind;
use crate::translation::target_formats::{pixel_format_of_a_colour_target, texels_are_the_consoles_bytes};
use graphics_layer_metal::list::{BoxBytes, BufferBytes, BufferHandle, Command, ListRecorder, RecordedList};
use graphics_layer_metal::native_library::{SharedBuffer, Work};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotAnswered {
    Context(NotOwn),
    /// A function of the game's this calls is not located, or one of several of its shape.
    NotLocated(&'static str),
    Places(PlacesError),
    /// The record of the place of a part is longer than the room given it here.
    RecordTooLong,
}

/// Where the game says the bytes of a copy come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SourceOfBytes {
    /// A buffer of the game, from this address of its memory on.
    Buffer(u64),
    /// Bytes of the CPU's memory at this address.
    MemoryOfTheCpu(u64),
}

/// A copy of bytes into a buffer as the layer read it from the game's records.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct AskedByteCopy {
    pub source: SourceOfBytes,
    pub target: BytesOfTheGame,
}

/// Which side of a copy between two textures is plain memory; nothing when neither or both are.
pub(super) fn rows_of(source: &SideOfACopy, target: &SideOfACopy) -> Option<RowsAre> {
    match (source.is_plain_memory, target.is_plain_memory) {
        (true, false) => Some(RowsAre::TheSource),
        (false, true) => Some(RowsAre::TheTarget),
        _ => None,
    }
}

/// What a call of the game's copy function is, as the watcher of the seam read it.
pub(super) enum Asked {
    /// The two records could not be read.
    NotRead,
    BetweenTextures {
        source: SideOfACopy,
        target: SideOfACopy,
    },
    /// Into a buffer, from a buffer or from the CPU's memory.
    Bytes(AskedByteCopy),
    /// Into a buffer of constants the device made no object for, or out of one: its address
    /// word is the place of its record, and nothing else says where its bytes are placed.
    BytesOfABufferWithoutAnAddress,
    /// Between a texture of the GPU and a texture in plain memory for the CPU, whose memory
    /// starts at `memory_address` (`memory_of_a_texture_in_plain_memory`).
    WithRows {
        source: SideOfACopy,
        target: SideOfACopy,
        rows_are: RowsAre,
        memory_address: Option<usize>,
    },
    /// Both sides are plain memory for the CPU.
    BothSidesInPlainMemory,
    MemoryToATexture,
    BetweenABufferAndATexture,
}

const MADE_BETWEEN_TEXTURES: usize = 0;
const MADE_BETWEEN_BUFFERS: usize = 1;
const MADE_FROM_MEMORY: usize = 2;
const LISTS_OPENED: usize = 3;
const BARRIERS_SENT: usize = 4;
const NO_BYTES: usize = 5;
const NOT_READ: usize = 6;
const NO_LIST_BETWEEN_TEXTURES: usize = 7;
const NO_ADDRESS: usize = 8;
const TARGET_NOT_HELD: usize = 9;
const SOURCE_NOT_HELD: usize = 10;
const NO_QUEUES: usize = 11;
const NO_BUFFER_OF_ITS_OWN: usize = 12;
const BOTH_PLAIN_MEMORY: usize = 13;
const MEMORY_TO_A_TEXTURE: usize = 14;
const BUFFER_AND_TEXTURE: usize = 15;
const BUFFERS_GIVEN_BACK: usize = 16;
const MADE_WITH_ROWS: usize = 17;
const ROWS_TWO_FORMATS: usize = 18;
const ROWS_NO_TEXEL: usize = 19;
const ROWS_PARTS_NOT_PAIRED: usize = 20;
const ROWS_NO_TEXTURE: usize = 21;
const ROWS_OF_SEVERAL_PARTS: usize = 22;
const ROWS_NOT_SAID: usize = 23;
const ROWS_DO_NOT_FIT: usize = 24;
const ROWS_WITHOUT_AN_ADDRESS: usize = 25;
const ROWS_OF_OTHER_BYTES: usize = 26;
const NAMES: [&str; 27] = [
    "made: between textures",
    "made: between buffers",
    "made: bytes of the CPU's memory into a buffer, through a buffer of the layer's own",
    "lists opened by the game's opener, the context having none",
    "calls at which the context had barriers gathered, sent by the game's sender",
    "nothing to make: a copy of no bytes",
    "NOT MADE: THE TWO RECORDS WERE NOT READ",
    "NOT MADE: NO LIST BETWEEN THE TWO TEXTURES (`textures_of_the_game` says why)",
    "NOT MADE: A BUFFER OF CONSTANTS WITHOUT AN OBJECT OF THE DEVICE'S",
    "NOT MADE: THE BOOK OF THE GAME'S MEMORY HOLDS NO BUFFER WITH ALL THE TARGET'S BYTES",
    "NOT MADE: THE BOOK OF THE GAME'S MEMORY HOLDS NO BUFFER WITH ALL THE SOURCE'S BYTES",
    "NOT MADE: THE LAYER'S QUEUES DO NOT STAND",
    "NOT MADE: THE DEVICE GAVE NO BUFFER FOR THE BYTES OF THE CPU'S MEMORY",
    "NOT MADE: BOTH SIDES ARE TEXTURES IN PLAIN MEMORY FOR THE CPU, not built",
    "NOT MADE: MEMORY OF THE CPU TO A TEXTURE, not built",
    "NOT MADE: BETWEEN A BUFFER AND A TEXTURE, which the game's function does not make either",
    "buffers of the layer's own given back, the lists that read them having run",
    "made: between a texture of the GPU and rows in plain memory",
    "NOT MADE: ROWS, THE TWO TEXTURES HAVE TWO FORMATS",
    "NOT MADE: ROWS, THE FORMAT'S TEXEL HAS NO SIZE KNOWN HERE",
    "NOT MADE: ROWS, THE SIDES NAME PARTS THE LAYER DOES NOT PAIR",
    "NOT MADE: ROWS, NO TEXTURE FOR THE SIDE OF THE GPU (`textures_of_the_game` says why)",
    "NOT MADE: ROWS OF A TEXTURE IN PLAIN MEMORY WITH MORE THAN ONE MIP OR LAYER, where the game's function is not asked",
    "NOT MADE: ROWS, THE GAME'S FUNCTION DID NOT SAY WHERE THEY LIE",
    "NOT MADE: ROWS THAT DO NOT HOLD THE PART",
    "NOT MADE: ROWS OF A TEXTURE IN PLAIN MEMORY THE DEVICE MADE NO OBJECT FOR, OR ONE WITHOUT BYTES",
    "NOT MADE: ROWS OF A FORMAT WHOSE TEXELS THE LAYER KEEPS IN OTHER BYTES THAN THE CONSOLE",
];

/// Where the memory of a texture in plain memory for the CPU starts. Its memory word is 0:
/// the game made a buffer of the device's for it, and its lock for the CPU asks that object
/// for the bytes (method +0x40) and adds the first byte of the part. `bytes_of_its_object`:
/// what the object the texture keeps says, where it keeps one.
pub(super) fn memory_of_a_texture_in_plain_memory(bytes_of_its_object: Option<u64>) -> Option<usize> {
    bytes_of_its_object.filter(|address| *address != 0).map(|address| address as usize)
}

type DescribeParts = unsafe extern "system" fn(described: *mut u8, texture: usize, part: u32) -> usize;
type PlaceOfAPart =
    unsafe extern "system" fn(place: *mut u8, described: *const u8, mip: u32, layer: u32, plane: u32, texture: usize) -> usize;

/// The game's two functions for the place of a part, and where the second writes it.
struct RowsOfTheGamesTextures {
    describe_parts: DescribeParts,
    place_of_a_part: PlaceOfAPart,
    places: CopyPartPlaces,
}

/// More than either function writes into its record (read in the one build: 6 bytes and 44).
const RECORD_BYTE_COUNT: usize = 64;

impl RowsOfTheGamesTextures {
    /// Where the rows of the one part of `texture` lie, a texture in plain memory of one mip
    /// and one layer.
    ///
    /// # Safety
    /// `texture` must be a live texture of sga, in the image the functions were located in.
    unsafe fn of_the_one_part(&self, texture: ResourceObject) -> Option<RowsLie> {
        let (mut described, mut place) = ([0u64; RECORD_BYTE_COUNT / 8], [0u64; RECORD_BYTE_COUNT / 8]);
        // SAFETY: the two functions are called as the game's copy function calls them: the
        // first describes part 0, the second places the first mip of the first layer and
        // plane of what was described. Both write only into the records given.
        unsafe {
            (self.describe_parts)(described.as_mut_ptr().cast(), texture.0, 0);
            (self.place_of_a_part)(place.as_mut_ptr().cast(), described.as_ptr().cast(), 0, 0, 0, texture.0);
            read_rows(&self.places, place.as_ptr() as usize)
        }
    }
}

/// The copy between a texture and rows, its rows in `held`.
/// Where the texels of `command`, a copy between a texture and rows, lie in its bytes.
fn texels_in_the_bytes(command: &Command, texel_byte_count: usize) -> Option<TexelsInTheBytes> {
    let (Command::CopyBufferToTexture { source: bytes, size, .. } | Command::CopyTextureToBuffer { target: bytes, size, .. }) = command
    else {
        return None;
    };
    Some(TexelsInTheBytes {
        bytes_of_a_row: size[0] as usize * texel_byte_count,
        rows_of_an_image: size[1],
        images: size[2],
        from_row_to_row: bytes.row_byte_count as usize,
        from_image_to_image: bytes.image_byte_count as usize,
    })
}

fn in_the_buffer(command: Command, held: BufferBytes) -> Command {
    match command {
        Command::CopyBufferToTexture {
            source,
            size,
            target,
            target_origin,
        } => Command::CopyBufferToTexture {
            source: BoxBytes { bytes: held, ..source },
            size,
            target,
            target_origin,
        },
        Command::CopyTextureToBuffer {
            source,
            source_origin,
            size,
            target,
        } => Command::CopyTextureToBuffer {
            source,
            source_origin,
            size,
            target: BoxBytes { bytes: held, ..target },
        },
        other => other,
    }
}

/// A copy as the layer makes it.
struct Made {
    list: RecordedList,
    /// The row it is counted in.
    counted_as: usize,
    /// The buffers of the layer's own the list reads, to be given back when it has run.
    reads_buffers_of_the_layers: Vec<BufferHandle>,
    /// What the list writes into buffers of the layer's own for a texture in plain memory:
    /// that texture, and the rows the bytes go to once the list has run.
    rows_read_back: Option<(ResourceObject, Vec<RowsToWrite>)>,
}

impl Made {
    fn of(list: RecordedList, counted_as: usize) -> Self {
        Self {
            list,
            counted_as,
            reads_buffers_of_the_layers: Vec::new(),
            rows_read_back: None,
        }
    }
}

/// The list of one copy between buffers.
fn list_between_buffers(source: BufferBytes, target: BufferBytes, byte_count: u64) -> RecordedList {
    let mut recorder = ListRecorder::new();
    recorder.record(Command::CopyBuffer {
        source,
        target,
        byte_count,
    });
    recorder.finish()
}

pub(super) struct CopiesAnsweredWhole {
    /// The game's copy function is one for both kinds of context and calls the opener and
    /// the sender of the graphics kind on the list block of either.
    games: GamesContext,
    rows: RowsOfTheGamesTextures,
    lists: &'static dyn PlaceInAList,
    counts: [AtomicU64; NAMES.len()],
    /// Buffers of the layer's own that lists recorded up to a moment read, the oldest first.
    read_by_lists: GivenBackAfterLists,
}

impl CopiesAnsweredWhole {
    /// # Safety
    /// `game` must be the running game's image with its code in place.
    pub(super) unsafe fn new(game: &LocatedGame<'_>, lists: &'static dyn PlaceInAList) -> Result<Self, NotAnswered> {
        let code = |name: &'static str| match game.discovery.is_look_alike(name) {
            true => Err(NotAnswered::NotLocated(name)),
            false => game.code_address(name).map_err(|_| NotAnswered::NotLocated(name)),
        };
        let places = CopyPartPlaces::from_fields(|field| game.field(field)).map_err(NotAnswered::Places)?;
        if places.record_byte_count() > RECORD_BYTE_COUNT {
            return Err(NotAnswered::RecordTooLong);
        }
        // SAFETY: functions discovery located in this image by where the game's copy
        // function calls them; their arguments were read at those calls.
        let rows = unsafe {
            RowsOfTheGamesTextures {
                describe_parts: std::mem::transmute::<usize, DescribeParts>(code("copy_parts_describe")?),
                place_of_a_part: std::mem::transmute::<usize, PlaceOfAPart>(code("copy_part_place")?),
                places,
            }
        };
        Ok(Self {
            rows,
            // SAFETY: passed on from the caller.
            games: unsafe { GamesContext::new(ContextKind::Graphics, game) }.map_err(NotAnswered::Context)?,
            lists,
            counts: Default::default(),
            read_by_lists: GivenBackAfterLists::new(),
        })
    }

    fn count(&self, what: usize) {
        self.counts[what].fetch_add(1, Ordering::Relaxed);
    }

    /// Answers one call of the game's copy function for the list block `list_block`.
    ///
    /// # Safety
    /// On the thread that records into the context `list_block` is the list block of, a live
    /// context of the game; the bytes a source in the CPU's memory names are readable, as
    /// they are for the game's function.
    pub(super) unsafe fn answer(&self, list_block: usize, asked: &Asked) {
        let context = self.games.context_of_list_block(list_block);
        // SAFETY: the caller's live context on its recording thread; the two functions are
        // called as the game's copy function calls them, in its order.
        let list = unsafe {
            if self.games.open_list(context).is_none() {
                self.count(LISTS_OPENED);
            }
            let list = ListObject(self.games.list_opened_if_none(context));
            // What this thread holds for the list was asked before the copy.
            super::compute_pass::put_in_what_this_thread_holds_for(list);
            if !self.games.gathered_barriers(context).is_none() {
                self.count(BARRIERS_SENT);
                self.games.send_gathered_barriers(context);
            }
            list
        };
        // SAFETY: passed on from the caller.
        match unsafe { self.list_of(asked) } {
            Ok(made) => {
                self.lists.put(list, Work::Compute(made.list));
                for buffer in made.reads_buffers_of_the_layers {
                    // SAFETY: a buffer this made, named by this one list alone, which is put:
                    // let go after the put, so that list counts however it came to be open.
                    unsafe { self.read_by_lists.let_go(buffer.0) };
                }
                if let Some((texture, rows)) = made.rows_read_back {
                    // SAFETY: buffers this made, named by this one list alone, which is put;
                    // the rows are the memory of the texture the game names as the target.
                    unsafe { super::rows_read_back::keep(texture, rows) };
                }
                self.count(made.counted_as);
            }
            Err(why) => self.count(why),
        }
        self.give_back_what_has_run();
        super::rows_read_back::write_those_whose_lists_have_run();
    }

    /// # Safety
    /// As `answer`.
    unsafe fn list_of(&self, asked: &Asked) -> Result<Made, usize> {
        match asked {
            Asked::NotRead => Err(NOT_READ),
            Asked::BothSidesInPlainMemory => Err(BOTH_PLAIN_MEMORY),
            Asked::WithRows {
                source,
                target,
                rows_are,
                memory_address,
            } => {
                // SAFETY: passed on from the caller.
                unsafe { self.list_with_rows(source, target, *rows_are, *memory_address) }
            }
            Asked::MemoryToATexture => Err(MEMORY_TO_A_TEXTURE),
            Asked::BetweenABufferAndATexture => Err(BUFFER_AND_TEXTURE),
            Asked::BytesOfABufferWithoutAnAddress => Err(NO_ADDRESS),
            Asked::BetweenTextures { source, target } => list_of_a_copy(super::textures_of_the_game::texture_for_a_copy, source, target)
                .map(|list| Made::of(list, MADE_BETWEEN_TEXTURES))
                .map_err(|_| NO_LIST_BETWEEN_TEXTURES),
            Asked::Bytes(AskedByteCopy { target, .. }) if target.byte_count == 0 => Err(NO_BYTES),
            Asked::Bytes(AskedByteCopy { source, target }) => {
                let held = |bytes, not_held| super::memory_of_the_game::buffer_bytes(bytes).map_err(|_| not_held);
                let target_bytes = held(*target, TARGET_NOT_HELD)?;
                match *source {
                    SourceOfBytes::Buffer(address) => {
                        let source = BytesOfTheGame {
                            address,
                            byte_count: target.byte_count,
                        };
                        let source_bytes = held(source, SOURCE_NOT_HELD)?;
                        Ok(Made::of(
                            list_between_buffers(source_bytes, target_bytes, target.byte_count),
                            MADE_BETWEEN_BUFFERS,
                        ))
                    }
                    SourceOfBytes::MemoryOfTheCpu(address) => {
                        // SAFETY: passed on from the caller: the game's function reads the same bytes.
                        let source_bytes = unsafe { self.staged(address as usize, target.byte_count) }?;
                        Ok(Made {
                            reads_buffers_of_the_layers: vec![source_bytes.buffer],
                            ..Made::of(
                                list_between_buffers(source_bytes, target_bytes, target.byte_count),
                                MADE_FROM_MEMORY,
                            )
                        })
                    }
                }
            }
        }
    }

    /// One copy for each part between the texture of the GPU and the rows of the texture in
    /// plain memory, which starts at `memory_address`. A buffer made for a part is given
    /// back here where a later part is refused: no list names it.
    ///
    /// # Safety
    /// As `answer`.
    unsafe fn list_with_rows(
        &self,
        source: &SideOfACopy,
        target: &SideOfACopy,
        rows_are: RowsAre,
        memory_address: Option<usize>,
    ) -> Result<Made, usize> {
        let mut buffers = Vec::new();
        // SAFETY: passed on from the caller.
        let made = unsafe { self.list_with_rows_in(&mut buffers, source, target, rows_are, memory_address) };
        let list = match made {
            Ok(list) => list,
            Err(why) => {
                for rows in buffers {
                    // SAFETY: made in the call above, with the queues standing, and named
                    // by no list.
                    unsafe { started().ok_or(NO_QUEUES)?.queue.library().give_back(rows.buffer.0) };
                }
                return Err(why);
            }
        };
        Ok(match rows_are {
            RowsAre::TheSource => Made {
                reads_buffers_of_the_layers: buffers.iter().map(|rows| rows.buffer).collect(),
                ..Made::of(list, MADE_WITH_ROWS)
            },
            RowsAre::TheTarget => Made {
                rows_read_back: Some((target.side.texture, buffers)),
                ..Made::of(list, MADE_WITH_ROWS)
            },
        })
    }

    /// As `list_with_rows`; every buffer made is added to `buffers`, with the rows of the
    /// game's it stands for.
    ///
    /// # Safety
    /// As `answer`.
    unsafe fn list_with_rows_in(
        &self,
        buffers: &mut Vec<RowsToWrite>,
        source: &SideOfACopy,
        target: &SideOfACopy,
        rows_are: RowsAre,
        memory_address: Option<usize>,
    ) -> Result<RecordedList, usize> {
        let memory_address = memory_address.ok_or(ROWS_WITHOUT_AN_ADDRESS)?;
        let (of_the_gpu, of_the_rows) = match rows_are {
            RowsAre::TheSource => (target, source),
            RowsAre::TheTarget => (source, target),
        };
        if source.facts.format != target.facts.format {
            return Err(ROWS_TWO_FORMATS);
        }
        if !texels_are_the_consoles_bytes(of_the_gpu.facts.format) {
            return Err(ROWS_OF_OTHER_BYTES);
        }
        let texel = pixel_format_of_a_colour_target(of_the_gpu.facts.format).map_err(|_| ROWS_NO_TEXEL)?;
        let parts =
            parts_with_rows((&source.side, &source.facts), (&target.side, &target.facts), rows_are).map_err(|_| ROWS_PARTS_NOT_PAIRED)?;
        let texture = CopiedTexture {
            handle: super::textures_of_the_game::texture_for_a_copy(of_the_gpu.of_the_device).map_err(|_| ROWS_NO_TEXTURE)?,
            facts: of_the_gpu.facts,
        };
        if of_the_rows.facts.mip_count != 1 || of_the_rows.facts.layer_count != 1 {
            return Err(ROWS_OF_SEVERAL_PARTS);
        }
        // SAFETY: the caller's live texture.
        let lie = unsafe { self.rows.of_the_one_part(of_the_rows.side.texture) }.ok_or(ROWS_NOT_SAID)?;
        let rows = RowsOfTheGame {
            first_byte: lie.first_byte,
            row_byte_count: lie.row_byte_count,
            // Not known here. The bytes of a part are those between the first and the last
            // texel the game's own copy of it reads or writes.
            memory_byte_count: u64::MAX,
        };
        let mut recorder = ListRecorder::new();
        for part in &parts {
            let (command, [first_byte, byte_count]) = command_of_a_part(
                part,
                &texture,
                &of_the_rows.facts,
                &rows,
                rows_are,
                texel.byte_count_of_a_texel() as u32,
            )
            .map_err(|_| ROWS_DO_NOT_FIT)?;
            let rows = memory_address + first_byte as usize;
            let texels = texels_in_the_bytes(&command, texel.byte_count_of_a_texel() as usize).ok_or(ROWS_DO_NOT_FIT)?;
            let buffer = self.buffer_of_the_layers(byte_count)?;
            buffers.push(RowsToWrite {
                buffer: buffer.handle,
                written_by_the_list: buffer.bytes.as_ptr() as usize,
                goes_to: GoesTo::Rows { rows, texels },
            });
            if rows_are == RowsAre::TheSource {
                // SAFETY: the rows the game's function reads for the same copy; the buffer
                // was made with as many bytes, for the layer alone.
                unsafe { std::ptr::copy_nonoverlapping(rows as *const u8, buffer.bytes.as_ptr(), byte_count as usize) };
            }
            let held = BufferBytes {
                buffer: buffer.handle,
                first_byte: 0,
            };
            recorder.record(in_the_buffer(command, held));
        }
        Ok(recorder.finish())
    }

    /// The bytes at `address` in a buffer of the layer's own. Whoever asks holds it, and gives
    /// it back when every list recorded by the moment after its list was put has run.
    ///
    /// # Safety
    /// `byte_count` bytes at `address` must be readable.
    unsafe fn staged(&self, address: usize, byte_count: u64) -> Result<BufferBytes, usize> {
        let buffer = self.buffer_of_the_layers(byte_count)?;
        // SAFETY: the caller's bytes; the buffer was made with as many, for the layer alone.
        unsafe { std::ptr::copy_nonoverlapping(address as *const u8, buffer.bytes.as_ptr(), byte_count as usize) };
        Ok(BufferBytes {
            buffer: buffer.handle,
            first_byte: 0,
        })
    }

    /// A buffer of the layer's own for a list of a copy to read or write, resident from now
    /// on: a commit reaches only what the queue's residency set holds. Giving it back takes
    /// it out of the set.
    fn buffer_of_the_layers(&self, byte_count: u64) -> Result<SharedBuffer, usize> {
        let started = started().ok_or(NO_QUEUES)?;
        let library = started.queue.library();
        library.make_shared_buffer(byte_count).ok_or(NO_BUFFER_OF_ITS_OWN)
    }

    fn give_back_what_has_run(&self) {
        for _ in 0..self.read_by_lists.give_back_what_has_run() {
            self.count(BUFFERS_GIVEN_BACK);
        }
    }

    pub(super) fn report(&self) -> StageReport {
        let mut counts: Vec<(&'static str, u64)> = NAMES
            .into_iter()
            .zip(self.counts.iter().map(|count| count.load(Ordering::Relaxed)))
            .collect();
        counts.push((
            "buffers of the layer's own that lists not yet run read, now",
            self.read_by_lists.waiting_count(),
        ));
        StageReport {
            name: "copy_answered_whole".to_string(),
            counts,
            first_difference: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_between_buffers_is_one_command_with_both_buffers_named() {
        let source = BufferBytes {
            buffer: BufferHandle(3),
            first_byte: 16,
        };
        let target = BufferBytes {
            buffer: BufferHandle(4),
            first_byte: 64,
        };
        let list = list_between_buffers(source, target, 40);
        let commands = graphics_layer_metal::list::read_list(list.words(), 0);
        assert_eq!(
            commands,
            Ok(vec![Command::CopyBuffer {
                source,
                target,
                byte_count: 40
            }])
        );
    }

    #[test]
    fn the_memory_of_a_texture_in_plain_memory_is_where_its_object_says_and_nowhere_without_one() {
        assert_eq!(memory_of_a_texture_in_plain_memory(Some(0x7000)), Some(0x7000));
        assert_eq!(memory_of_a_texture_in_plain_memory(None), None, "no object of the device's");
        assert_eq!(memory_of_a_texture_in_plain_memory(Some(0)), None, "an object without bytes");
    }

    #[test]
    fn every_reason_has_its_row_and_what_is_not_made_stands_in_capitals() {
        assert_eq!(NAMES[ROWS_OF_OTHER_BYTES], NAMES[NAMES.len() - 1]);
        for reason in [
            NOT_READ,
            NO_LIST_BETWEEN_TEXTURES,
            NO_ADDRESS,
            TARGET_NOT_HELD,
            SOURCE_NOT_HELD,
            NO_QUEUES,
        ] {
            assert!(NAMES[reason].starts_with("NOT MADE: "));
        }
        for reason in [NO_BUFFER_OF_ITS_OWN, BOTH_PLAIN_MEMORY, MEMORY_TO_A_TEXTURE, BUFFER_AND_TEXTURE] {
            assert!(NAMES[reason].starts_with("NOT MADE: "));
        }
        for reason in ROWS_TWO_FORMATS..=ROWS_WITHOUT_AN_ADDRESS {
            assert!(NAMES[reason].starts_with("NOT MADE: ROWS"));
        }
    }

    #[test]
    fn the_rows_of_a_copy_are_named_by_the_buffer_that_holds_them() {
        use graphics_layer_metal::list::TextureLevel;
        use graphics_layer_metal::render_pass::TextureHandle;
        let held = BufferBytes {
            buffer: BufferHandle(9),
            first_byte: 512,
        };
        let open = BoxBytes {
            bytes: BufferBytes::LATE,
            row_byte_count: 256,
            image_byte_count: 1024,
        };
        let level = TextureLevel {
            texture: TextureHandle(2),
            slice: 0,
            mip_level: 0,
        };
        let into = Command::CopyBufferToTexture {
            source: open,
            size: [4, 4, 1],
            target: level,
            target_origin: [0; 3],
        };
        let out_of = Command::CopyTextureToBuffer {
            source: level,
            source_origin: [0; 3],
            size: [4, 4, 1],
            target: open,
        };
        let named = BoxBytes { bytes: held, ..open };
        assert!(matches!(in_the_buffer(into, held), Command::CopyBufferToTexture { source, .. } if source == named));
        assert!(matches!(in_the_buffer(out_of, held), Command::CopyTextureToBuffer { target, .. } if target == named));
    }
}
