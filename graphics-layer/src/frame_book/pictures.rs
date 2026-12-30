//! Pictures for the frame book, on request only: what the targets of render passes hold,
//! copied out of the GPU right behind the pass and said as numbers. A tool for finding
//! where a frame goes wrong; it changes nothing of what the layer draws.
//!
//! - **Asked by a file** beside the book, the book's name with `.wanted`, looked for once a
//!   frame and only where a book is named. It is taken away when read. One line:
//!   - `every target`, or `every target after <count> draws`: the next frame the book can
//!     write whole (after a frame of more draws than the count) has, behind every render
//!     pass, each target the pass stores, as a file of floats (`exr`) and as a line of the
//!     pass. That book is `<book>.frame<number>` and its folder `<book>.frame<number>.pictures`,
//!     so that a second request in the same run leaves the first as it is.
//!   - `every target of <frames> frames`, with `after <count> draws` behind it or not: that
//!     many frames in a row, each in a file `<book>.frame<number>` of its own with a line for
//!     every piece and every target, and the pictures made small (every so-many-th texel,
//!     about `WIDTH_OF_A_SMALL_PICTURE` wide; the numbers are of all texels). Not the book's
//!     whole frame: no times, no counts.
//!   - `watch <frames> <place> <place> ...`: for that many frames, the targets of every pass
//!     recorded from one of the places (as the book says them, `+0x...`), as lines only, in
//!     `<book>.watched`. A target the pass keeps at its start is also copied in front of
//!     the pass, and the line says whether its bytes are the ones last seen of it.
//! - **What a line says** for every component: the least, the middle and the greatest of
//!   the numbers that are finite, and how many texels hold what is no number or infinite.
//! - **Who copies** is the queue (`platform::pictures_of_the_queue`): it commits the piece
//!   alone, then one copy in a commit of its own, and waits for it. This file decides what
//!   is copied and reads the bytes.
//!
//! Longer than a file should be: the three ways of asking share the plan of a copy, the
//! lines and the state of the frames, and are told apart in few places.
//!
//! - **What dispatches write** is copied behind their run: the textures the recorder of the
//!   run says its programs write (`RecordedList::textures_its_programs_write`, said only
//!   while pictures are asked for), each with the place of its dispatch: the first level of
//!   the first layer, or of every plane of a volume, the planes one under another in the
//!   picture. A dispatch recorded before the request was read says none.
//!
//! What a draw or a dispatch reads is another request, of `super::inputs`.
//!
//! NOT COPIED, each said in a line or counted: the stencil plane, a texture of samples, the
//! packed formats of sixteen bits, a copy of more bytes than `MOST_BYTES_OF_A_COPY`, a
//! target the pass discards, the buffers dispatches write, and what a pass or a dispatch
//! only reads.
use super::described::{Target, targets_of};
use super::exr;
use super::texels::{MOST_COMPONENTS, Summary, Texels, numbers_of_the_depth_plane, summary_of, texels_of_a_colour};
use crate::target_textures::SeenByAHandle;
use graphics_layer_metal::list::RecordedList;
use graphics_layer_metal::native_library::Work;
use graphics_layer_metal::pass_list::read_pass_list;
use graphics_layer_metal::pixel_format::TargetPixelFormat;
use graphics_layer_metal::render_pass::{TextureHandle, TexturePart};
use graphics_layer_metal::texture_view::ViewTextureType;
use std::collections::BTreeMap;
use graphics_layer_metal::fast_hash::{Map as HashMap};
use std::hash::{DefaultHasher, Hasher};
use std::path::{Path, PathBuf};

/// The most bytes one copy brings, which is the memory the queue holds for it. Not measured:
/// a level of 3840 by 2160 texels of eight bytes fits.
pub const MOST_BYTES_OF_A_COPY: u64 = 96 << 20;

/// About how wide the picture of a target is among those of frames in a row.
const WIDTH_OF_A_SMALL_PICTURE: u32 = 320;

/// The most copies of one watched frame. Not measured: a bound on the time a frame takes.
const MOST_COPIES_OF_A_WATCHED_FRAME: usize = 48;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wanted {
    /// Once a frame of at least this many draws was shown.
    EveryTarget {
        least_draws: u64,
    },
    /// Every target of this many frames in a row, small, from such a frame on.
    FramesInARow {
        frames: u32,
        least_draws: u64,
    },
    Watched {
        frames: u32,
        places: Vec<String>,
    },
}

/// What the text of a request asks for; nothing where it is none of the two lines.
pub fn wanted_of(text: &str) -> Option<Wanted> {
    let mut words = text.split_whitespace();
    match (words.next()?, words.next()?) {
        ("every", "target") => {
            let rest: Vec<&str> = words.collect();
            let (frames, after) = match rest.as_slice() {
                ["of", frames, "frames", after @ ..] => (Some(frames.parse().ok().filter(|frames| *frames > 0)?), after),
                after => (None, after),
            };
            let least_draws = match after {
                [] => 0,
                ["after", count, "draws"] => count.parse::<u64>().ok()?.checked_add(1)?,
                _ => return None,
            };
            Some(match frames {
                Some(frames) => Wanted::FramesInARow { frames, least_draws },
                None => Wanted::EveryTarget { least_draws },
            })
        }
        ("watch", frames) => {
            let frames = frames.parse().ok().filter(|frames| *frames > 0)?;
            let places: Vec<String> = words.map(str::to_string).collect();
            (!places.is_empty()).then_some(Wanted::Watched { frames, places })
        }
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    InFrontOfThePiece,
    BehindThePiece,
}

/// One level of one layer of a target, to be copied out whole.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CopyOfATarget {
    /// The piece's number among the frame's, and the word of its place.
    pub piece: usize,
    pub place: u64,
    pub name: String,
    pub when: When,
    pub part: TexturePart,
    pub pixel_format: TargetPixelFormat,
    pub texels: Texels,
    /// The slice to copy from, and the plane of depth in it: a volume has planes, not slices.
    pub slice: u32,
    pub plane: u32,
    /// How many planes of depth from `plane` on; one but for a whole volume.
    pub plane_count: u32,
    pub width: u32,
    pub height: u32,
}

impl CopyOfATarget {
    pub fn row_byte_count(&self) -> u32 {
        self.width * self.texels.byte_count_of_a_texel() as u32
    }

    pub fn byte_count(&self) -> u64 {
        self.byte_count_of_a_plane() * u64::from(self.plane_count)
    }

    pub fn byte_count_of_a_plane(&self) -> u64 {
        u64::from(self.row_byte_count()) * u64::from(self.height)
    }

    fn key(&self) -> (u64, u32, u32) {
        (self.part.texture.0, self.part.mip_level, self.part.layer)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum NotCopied {
    TheStencilPlane,
    DiscardedByThePass,
    NotInTheBookOfTargetTextures,
    ATextureOfSamples,
    APackedFormatOfSixteenBits,
    MoreBytesThanACopyBrings,
}

impl NotCopied {
    fn said(self) -> &'static str {
        match self {
            NotCopied::TheStencilPlane => "not copied: the stencil plane",
            NotCopied::DiscardedByThePass => "not copied: the pass discards it",
            NotCopied::NotInTheBookOfTargetTextures => "NOT COPIED: not in the book of target textures",
            NotCopied::ATextureOfSamples => "NOT COPIED: a texture of samples",
            NotCopied::APackedFormatOfSixteenBits => "NOT COPIED: a packed format of sixteen bits",
            NotCopied::MoreBytesThanACopyBrings => "NOT COPIED: a level of more bytes than a copy brings",
        }
    }
}

/// The copy of `target` of the piece `piece`, the handle of the target showing `seen`.
pub fn copy_of(piece: usize, place: u64, target: &Target, when: When, seen: Option<SeenByAHandle>) -> Result<CopyOfATarget, NotCopied> {
    if target.name == "stencil" {
        return Err(NotCopied::TheStencilPlane);
    }
    if when == When::BehindThePiece && target.at_end == "discarded" {
        return Err(NotCopied::DiscardedByThePass);
    }
    let seen = seen.ok_or(NotCopied::NotInTheBookOfTargetTextures)?;
    if seen.sample_count != 1 {
        return Err(NotCopied::ATextureOfSamples);
    }
    let texels = match seen.pixel_format {
        TargetPixelFormat::Colour(colour) => texels_of_a_colour(colour),
        TargetPixelFormat::Depth(depth) => texels_of_a_colour(numbers_of_the_depth_plane(depth)),
        TargetPixelFormat::StencilInTheSecondComponent(_) => return Err(NotCopied::TheStencilPlane),
    }
    .ok_or(NotCopied::APackedFormatOfSixteenBits)?;
    let is_a_volume = seen.texture_type == ViewTextureType::Volume;
    let copy = CopyOfATarget {
        piece,
        place,
        name: target.name.clone(),
        when,
        part: target.part,
        pixel_format: seen.pixel_format,
        texels,
        slice: if is_a_volume { 0 } else { target.part.layer },
        plane: if is_a_volume { target.part.layer } else { 0 },
        plane_count: 1,
        width: (seen.width >> target.part.mip_level).max(1),
        height: (seen.height >> target.part.mip_level).max(1),
    };
    let byte_count = u64::from(copy.width) * u64::from(copy.height) * copy.texels.byte_count_of_a_texel() as u64;
    (byte_count <= MOST_BYTES_OF_A_COPY)
        .then_some(copy)
        .ok_or(NotCopied::MoreBytesThanACopyBrings)
}

/// The copy of the texture `texture`, the `number`-th a compute piece says its dispatches
/// write, which shows `seen`: its first level, of its first layer or of every plane of a
/// volume, behind the piece.
pub fn copy_of_what_a_dispatch_writes(
    piece: usize,
    place: u64,
    number: usize,
    texture: TextureHandle,
    seen: Option<SeenByAHandle>,
) -> Result<CopyOfATarget, NotCopied> {
    let first = Target {
        name: format!("written {number}"),
        part: TexturePart {
            texture,
            mip_level: 0,
            layer: 0,
        },
        at_start: "kept",
        at_end: "stored",
    };
    let mut copy = copy_of(piece, place, &first, When::BehindThePiece, seen)?;
    if let Some(volume) = seen.filter(|seen| seen.texture_type == ViewTextureType::Volume) {
        copy.plane_count = volume.depth;
    }
    (copy.byte_count() <= MOST_BYTES_OF_A_COPY)
        .then_some(copy)
        .ok_or(NotCopied::MoreBytesThanACopyBrings)
}

/// What the queue is to copy around one piece of a commit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AroundAPiece {
    pub in_front: Vec<CopyOfATarget>,
    pub behind: Vec<CopyOfATarget>,
}

const NAMES_OF_COMPONENTS: [&str; MOST_COMPONENTS] = ["R", "G", "B", "A"];

fn said_of_a_summary(name: &str, summary: &Summary) -> String {
    let numbers = match summary.least_middle_greatest {
        Some([least, middle, greatest]) => format!("least {least} middle {middle} greatest {greatest}"),
        None => "no finite number".to_string(),
    };
    let mut said = format!("{name} {numbers}");
    if summary.not_numbers != 0 {
        said.push_str(&format!(", NOT NUMBERS {}", summary.not_numbers));
    }
    if summary.infinite != 0 {
        said.push_str(&format!(", INFINITE {}", summary.infinite));
    }
    said
}

/// The components of every texel of `bytes`, texel after texel.
fn values_of(copy: &CopyOfATarget, bytes: &[u8]) -> Vec<f32> {
    let component_count = copy.texels.component_count();
    let mut values = Vec::with_capacity(bytes.len() / copy.texels.byte_count_of_a_texel() * component_count);
    for texel in bytes.chunks_exact(copy.texels.byte_count_of_a_texel()) {
        values.extend_from_slice(&copy.texels.components(texel)[..component_count]);
    }
    values
}

/// What the numbers of a copy are, component by component.
fn said_of_the_values(copy: &CopyOfATarget, values: &[f32]) -> String {
    let component_count = copy.texels.component_count();
    let of_components: Vec<String> = (0..component_count)
        .map(|component| {
            let mut of_one: Vec<f32> = values.iter().skip(component).step_by(component_count).copied().collect();
            let name = if component_count == 1 {
                "value"
            } else {
                NAMES_OF_COMPONENTS[component]
            };
            said_of_a_summary(name, &summary_of(&mut of_one))
        })
        .collect();
    let planes = if copy.plane_count == 1 {
        String::new()
    } else {
        format!(" x {} planes", copy.plane_count)
    };
    format!(
        "{} x {}{planes} of level {} layer {}, Metal's format {}: {}",
        copy.width,
        copy.height,
        copy.part.mip_level,
        copy.part.layer,
        copy.pixel_format.metal_number(),
        of_components.join("; ")
    )
}

/// A picture of `width` by `height` made small: every n-th texel of every n-th row, n the
/// least that brings the width to `WIDTH_OF_A_SMALL_PICTURE` or under. Its width, height
/// and values.
fn every_nth_texel(width: u32, height: u32, component_count: usize, values: &[f32]) -> (u32, u32, Vec<f32>) {
    let step = width.div_ceil(WIDTH_OF_A_SMALL_PICTURE).max(1) as usize;
    let row_length = width as usize * component_count;
    let mut small = Vec::new();
    for row in values.chunks_exact(row_length).step_by(step) {
        for texel in row.chunks_exact(component_count).step_by(step) {
            small.extend_from_slice(texel);
        }
    }
    (width.div_ceil(step as u32), height.div_ceil(step as u32), small)
}

fn hash_of(bytes: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    hasher.write(bytes);
    hasher.finish()
}

/// Where a texture's bytes were last seen, and what they were.
#[derive(Clone, Copy)]
struct Left {
    frame: u64,
    piece: usize,
    hash: u64,
}

enum Mode {
    EveryTarget,
    FramesInARow { frames_left: u32 },
    Watched { frames_left: u32, places: Vec<String> },
}

/// A line for the book's whole frame (of the piece) or for the file of what is watched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    OfAPieceOfTheWholeFrame {
        piece: usize,
        text: String,
    },
    /// Of the file of one of the frames in a row.
    OfAFrame {
        frame: u64,
        text: String,
    },
    Watched(String),
}

/// What is to be written for a copy that was read.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Said {
    pub line: Option<Line>,
    /// A file of the folder of pictures, by its name.
    pub file: Option<(String, Vec<u8>)>,
}

#[derive(Default)]
pub struct Pictures {
    /// Asked for and not begun: every target, with the least draws of the frame before it.
    /// It waits for such a frame and for the book's next whole frame.
    every_target_is_asked: Option<u64>,
    /// Asked for and not begun: frames in a row, and the least draws of the frame before.
    frames_in_a_row_are_asked: Option<(u32, u64)>,
    /// The frame whose pictures were taken, until the book has written that frame.
    frame_with_pictures: Option<u64>,
    mode: Option<Mode>,
    frame: u64,
    pieces_this_frame: usize,
    copies_this_frame: usize,
    last_left: HashMap<(u64, u32, u32), Left>,
    /// What the copy in front of a piece found, for the line of the copy behind it.
    found_in_front: HashMap<(u64, u32, u32), String>,
    counts: BTreeMap<&'static str, u64>,
}

impl Pictures {
    fn count(&mut self, name: &'static str) {
        *self.counts.entry(name).or_default() += 1;
    }

    pub fn is_on(&self) -> bool {
        self.mode.is_some()
    }

    /// Whether a request waits or runs.
    pub fn is_asked_or_on(&self) -> bool {
        self.is_on() || self.every_target_is_asked.is_some() || self.frames_in_a_row_are_asked.is_some()
    }

    /// Whether the book is to write its next frame whole, a file being there or not: every
    /// target is asked for, and the frame shown last had `draws_of_the_frame_shown`.
    pub fn every_target_is_asked(&self, draws_of_the_frame_shown: u64) -> bool {
        self.every_target_is_asked.is_some_and(|least| draws_of_the_frame_shown >= least)
    }

    /// The frame whose pictures were taken, whose book is written now: asked once.
    pub fn take_the_frame_with_pictures(&mut self) -> Option<u64> {
        self.frame_with_pictures.take()
    }

    /// The frame that is being copied or counted.
    pub fn frame(&self) -> u64 {
        self.frame
    }

    /// A request was read. One at a time: a second while one runs is left out and counted.
    pub fn is_asked(&mut self, wanted: Option<Wanted>) {
        match wanted {
            None => self.count("REQUESTS NOT UNDERSTOOD"),
            Some(_) if self.is_asked_or_on() => self.count("REQUESTS LEFT OUT: one was running"),
            Some(Wanted::EveryTarget { least_draws }) => self.every_target_is_asked = Some(least_draws),
            Some(Wanted::FramesInARow { frames, least_draws }) => self.frames_in_a_row_are_asked = Some((frames, least_draws)),
            Some(Wanted::Watched { frames, places }) => {
                self.count("requests to watch places");
                self.mode = Some(Mode::Watched {
                    frames_left: frames + 1,
                    places,
                })
            }
        }
    }

    /// A frame of `draws_of_the_frame_shown` was shown and the frame `frame` begins;
    /// `a_whole_frame_begins`: the book writes it down whole.
    pub fn a_frame_begins(&mut self, frame: u64, a_whole_frame_begins: bool, draws_of_the_frame_shown: u64) {
        self.frame = frame;
        self.pieces_this_frame = 0;
        self.copies_this_frame = 0;
        self.found_in_front.clear();
        self.mode = match self.mode.take() {
            Some(Mode::Watched { frames_left, places }) if frames_left > 1 => Some(Mode::Watched {
                frames_left: frames_left - 1,
                places,
            }),
            Some(Mode::FramesInARow { frames_left }) if frames_left > 1 => Some(Mode::FramesInARow {
                frames_left: frames_left - 1,
            }),
            _ => None,
        };
        if let Some((frames, least_draws)) = self.frames_in_a_row_are_asked
            && draws_of_the_frame_shown >= least_draws
        {
            self.frames_in_a_row_are_asked = None;
            self.count("requests for frames in a row");
            self.mode = Some(Mode::FramesInARow { frames_left: frames });
        }
        if self.mode.is_none() {
            self.last_left.clear();
        }
        if self.every_target_is_asked(draws_of_the_frame_shown) && a_whole_frame_begins && self.mode.is_none() {
            self.every_target_is_asked = None;
            self.frame_with_pictures = Some(frame);
            self.count("whole frames with pictures");
            self.mode = Some(Mode::EveryTarget);
        }
    }

    /// What is to be copied around each of `works`, which are committed now; `first_piece`
    /// is the book's number of the first among its whole frame's. `place` says a place as
    /// the book does, `seen` what a handle shows. With it the lines of what is not copied.
    pub fn of_these(
        &mut self,
        works: &[Work],
        first_piece: Option<usize>,
        place: &dyn Fn(u64) -> String,
        seen: &dyn Fn(TextureHandle) -> Option<SeenByAHandle>,
    ) -> (Vec<AroundAPiece>, Vec<Line>) {
        let first_piece = first_piece.unwrap_or(self.pieces_this_frame);
        self.pieces_this_frame += works.len();
        let mut around = vec![AroundAPiece::default(); works.len()];
        let mut lines = Vec::new();
        for (index, work) in works.iter().enumerate() {
            let piece = first_piece + index;
            let (kind, list) = match work {
                Work::Pass(list) => ("render pass", Some(list)),
                Work::Compute(list) => ("compute", Some(list)),
                Work::Upscale(..) => ("upscale", None),
            };
            let place_of_the_piece = place(list.map_or(0, RecordedList::place));
            let watched_places = match &self.mode {
                None => return (Vec::new(), lines),
                Some(Mode::EveryTarget) => None,
                Some(Mode::FramesInARow { .. }) => {
                    lines.push(self.line(piece, &place_of_the_piece, kind.to_string()));
                    None
                }
                Some(Mode::Watched { places, .. }) => Some(places.clone()),
            };
            let is_watched = |from: u64| watched_places.as_ref().is_none_or(|places| places.contains(&place(from)));
            // Each thing to copy: where it comes from, the copy or why there is none, and
            // whether the piece begins with what it held.
            let mut wanted: Vec<(u64, String, Result<CopyOfATarget, NotCopied>, bool)> = Vec::new();
            match work {
                Work::Pass(list) if is_watched(list.place()) => match read_pass_list(list.words(), list.upload_bytes().len()) {
                    Ok(pass) => wanted.extend(targets_of(&pass.targets).into_iter().map(|target| {
                        let copy = copy_of(piece, list.place(), &target, When::BehindThePiece, seen(target.part.texture));
                        (list.place(), target.name, copy, target.at_start == "kept")
                    })),
                    Err(_) => self.count("PASSES NOT READ BACK"),
                },
                Work::Compute(list) => {
                    let written = list.textures_its_programs_write().iter().enumerate();
                    wanted.extend(written.filter(|(_, (from, _))| is_watched(*from)).map(|(number, (from, texture))| {
                        let copy = copy_of_what_a_dispatch_writes(piece, *from, number, *texture, seen(*texture));
                        (*from, format!("written {number}"), copy, true)
                    }));
                }
                Work::Pass(_) | Work::Upscale(..) => {}
            }
            for (from, name, copy, kept_at_the_start) in wanted {
                match copy {
                    Ok(_) if watched_places.is_some() && self.copies_this_frame >= MOST_COPIES_OF_A_WATCHED_FRAME => {
                        self.count("NOT COPIED: more copies than a watched frame has");
                    }
                    Ok(copy) => {
                        self.copies_this_frame += 1;
                        if watched_places.is_some() && kept_at_the_start {
                            around[index].in_front.push(CopyOfATarget {
                                when: When::InFrontOfThePiece,
                                ..copy.clone()
                            });
                        }
                        around[index].behind.push(copy);
                    }
                    Err(why) => {
                        self.count(why.said());
                        lines.push(self.line(piece, &place(from), format!("{name}: {}", why.said())));
                    }
                }
            }
        }
        (around, lines)
    }

    fn line(&self, piece: usize, place: &str, text: String) -> Line {
        match self.mode {
            Some(Mode::Watched { .. }) => Line::Watched(format!("frame {} piece {piece} from {place}: {text}", self.frame)),
            Some(Mode::FramesInARow { .. }) => Line::OfAFrame {
                frame: self.frame,
                text: format!("piece {piece:04} from {place}: {text}"),
            },
            _ => Line::OfAPieceOfTheWholeFrame { piece, text },
        }
    }

    /// The copy `copy` was made and `bytes` are its texels, row after row.
    pub fn copied(&mut self, copy: &CopyOfATarget, bytes: &[u8], place: &dyn Fn(u64) -> String) -> Said {
        self.count("copies read");
        let hash = hash_of(bytes);
        let left = Left {
            frame: self.frame,
            piece: copy.piece,
            hash,
        };
        let watched = matches!(self.mode, Some(Mode::Watched { .. }));
        if copy.when == When::InFrontOfThePiece {
            let found = match self.last_left.insert(copy.key(), left) {
                Some(before) if before.hash == hash => {
                    format!("at its start as frame {} piece {} left it", before.frame, before.piece)
                }
                Some(before) => format!("AT ITS START NOT AS FRAME {} PIECE {} LEFT IT", before.frame, before.piece),
                None => "at its start: not seen before".to_string(),
            };
            self.found_in_front.insert(copy.key(), found);
            return Said::default();
        }
        self.last_left.insert(copy.key(), left);
        let values = values_of(copy, bytes);
        let mut text = format!("{}: {}", copy.name, said_of_the_values(copy, &values));
        if let Some(found) = self.found_in_front.remove(&copy.key()) {
            text.push_str(&format!("; {found}"));
        }
        let file = (!watched).then(|| {
            let name = format!(
                "{:04}_{}_{}_level{}_layer{}_metal{}.exr",
                copy.piece,
                place(copy.place),
                copy.name.replace(' ', ""),
                copy.part.mip_level,
                copy.part.layer,
                copy.pixel_format.metal_number()
            );
            let as_halves = copy.texels.fits_floats_of_sixteen_bits();
            let component_count = copy.texels.component_count();
            let bytes = match self.mode {
                Some(Mode::FramesInARow { .. }) => {
                    let (width, height, values) = every_nth_texel(copy.width, copy.height * copy.plane_count, component_count, &values);
                    exr::file_of(width, height, component_count, &values, as_halves)
                }
                _ => exr::file_of(copy.width, copy.height * copy.plane_count, component_count, &values, as_halves),
            };
            text.push_str(&format!(", file {name}"));
            (name, bytes)
        });
        Said {
            line: Some(self.line(copy.piece, &place(copy.place), text)),
            file,
        }
    }

    /// The copy `copy` was not made, and `why`.
    pub fn was_not_copied(&mut self, copy: &CopyOfATarget, why: &'static str, place: &dyn Fn(u64) -> String) -> Line {
        self.count(why);
        self.line(copy.piece, &place(copy.place), format!("{}: {why}", copy.name))
    }

    /// Nothing more is copied: `why`. What was asked for is given up.
    pub fn stop(&mut self, why: &'static str) {
        self.count(why);
        self.mode = None;
        self.every_target_is_asked = None;
        self.frames_in_a_row_are_asked = None;
    }

    pub fn rows(&self) -> impl Iterator<Item = (&'static str, u64)> + '_ {
        self.counts.iter().map(|(name, count)| (*name, *count))
    }
}

/// The file a request is looked for in, beside the book `book`.
pub fn file_of_a_request(book: &Path) -> PathBuf {
    beside(book, "wanted")
}

/// The book of the frame `frame`, written with pictures, beside the book `book`.
pub fn book_of_a_frame_with_pictures(book: &Path, frame: u64) -> PathBuf {
    beside(book, &format!("frame{frame}"))
}

/// The folder of the pictures of the frame `frame`, beside the book `book`.
pub fn folder_of_pictures(book: &Path, frame: u64) -> PathBuf {
    beside(&book_of_a_frame_with_pictures(book, frame), "pictures")
}

/// The file of the lines of what is watched, beside the book `book`.
pub fn file_of_what_is_watched(book: &Path) -> PathBuf {
    beside(book, "watched")
}

pub(super) fn beside(book: &Path, ending: &str) -> PathBuf {
    let mut name = book.as_os_str().to_os_string();
    name.push(".");
    name.push(ending);
    PathBuf::from(name)
}

#[cfg(test)]
mod tests;
