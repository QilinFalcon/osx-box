//! The rows a copy of the game's reads back out of a texture of the GPU into a texture in
//! plain memory for the CPU (`super::copy_pass`). The list of the copy writes a buffer of
//! the layer's own; the bytes go into the game's rows by the CPU once that list has run:
//!
//! - before a fence of the game's is paid (`crate::platform::around_the_queues`), so that
//!   the game does not see its work as done with rows that are not written;
//! - before a lock of such a texture returns (`super::locks_for_the_cpu`), which is where
//!   the game reads them;
//! - at the next copy the game asks for.
//!
//! What programs wrote into a texture the game reads by the CPU goes the same way back
//! (`super::textures_the_cpu_reads`), laid out as the console's GPU keeps it.
//!
//! WHAT PROTECTS THE GAME'S MEMORY HERE: rows are written only while their texture stands.
//! The game's release of a texture takes what waits for it away under the same lock a
//! write is made under, before the game frees the memory (`super::texture_lives`).
//!
//! WHO ASKS is counted by the place in the game's code its copy function returns to and by
//! the texture's shape (`asked_from`), until the readers are named in the README; those
//! rows go then.
//!
//! Not waited for: a lock that comes before the list has run finds the rows as they were,
//! and is counted.
use super::given_back_after_lists::GivenBackAfterLists;
use crate::pass::bound::ResourceObject;
use crate::platform::resource_memory::LayoutOfATexture;
use crate::platform::start::started;
use crate::report::{StageReport, count_name_kept_once};
use crate::resources::texture::TextureFacts;
use crate::submission::lists_of_the_game::Moment;
use graphics_layer_metal::list::BufferHandle;
use std::collections::{BTreeMap, VecDeque};
use graphics_layer_metal::fast_hash::{Map as HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

/// Bytes a list writes into a buffer of the layer's own, and where in the game's memory they go.
#[derive(Clone, Debug)]
pub(super) struct RowsToWrite {
    pub buffer: BufferHandle,
    /// The buffer's bytes for the processor.
    pub written_by_the_list: usize,
    pub goes_to: GoesTo,
}

#[derive(Clone, Debug)]
pub(super) enum GoesTo {
    /// Rows as the buffer has them, for a texture in plain memory. `rows` is the first texel
    /// of the copy in the game's memory.
    Rows { rows: usize, texels: TexelsInTheBytes },
    /// Where the console's GPU keeps them, for a texture of the GPU
    /// (`super::textures_the_cpu_reads`): its bytes begin at `memory`, the buffer holds `parts`.
    ATextureOfTheGpu {
        memory: usize,
        layout: Arc<LayoutOfATexture>,
        parts: Arc<[PartInTheBuffer]>,
    },
}

/// One level of one layer, or of one slice of a volume, in a buffer: its texels row after
/// row, nothing between.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PartInTheBuffer {
    pub level: u32,
    /// The layer or the slice.
    pub chain: u32,
    pub size: [u32; 2],
    pub first_byte: u64,
    pub row_byte_count: u32,
}

impl PartInTheBuffer {
    pub fn byte_count(&self) -> u64 {
        u64::from(self.row_byte_count) * u64::from(self.size[1])
    }
}

impl RowsToWrite {
    /// The whole texture this writes, by where its memory begins, and the bytes of its buffer.
    fn whole_texture(&self) -> Option<(usize, u64)> {
        match &self.goes_to {
            GoesTo::Rows { .. } => None,
            GoesTo::ATextureOfTheGpu { memory, parts, .. } => Some((*memory, parts.iter().map(PartInTheBuffer::byte_count).sum())),
        }
    }

    /// # Safety
    /// The list that writes the buffer has run, the buffer stands with every byte named here,
    /// and the memory is a texture's of the game that has not been given back.
    unsafe fn write(&self) {
        match &self.goes_to {
            GoesTo::Rows { rows, texels } => {
                for row in texels.rows() {
                    let (written, of_the_game) = ((self.written_by_the_list + row) as *const u8, (rows + row) as *mut u8);
                    // SAFETY: as the caller says.
                    unsafe { std::ptr::copy_nonoverlapping(written, of_the_game, texels.bytes_of_a_row) };
                }
            }
            GoesTo::ATextureOfTheGpu { memory, layout, parts } => {
                let chain_count = parts.iter().map(|part| u64::from(part.chain) + 1).max().unwrap_or(0);
                // SAFETY: as the caller says; the texture has a chain for each layer or slice.
                let of_the_game =
                    unsafe { std::slice::from_raw_parts_mut(*memory as *mut u8, (chain_count * layout.chain_byte_count()) as usize) };
                for part in parts.iter() {
                    let first = (self.written_by_the_list + part.first_byte as usize) as *const u8;
                    // SAFETY: as the caller says.
                    let rows = unsafe { std::slice::from_raw_parts(first, part.byte_count() as usize) };
                    layout
                        .put(part.level, part.chain, rows, of_the_game)
                        .expect("the part's own rows, from the same layout");
                }
            }
        }
    }
}

/// Where the texels of a copy lie in its bytes, from its first texel on. Between two rows
/// of a copy that is narrower than its texture lie texels the copy does not write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TexelsInTheBytes {
    pub bytes_of_a_row: usize,
    pub rows_of_an_image: u32,
    pub images: u32,
    pub from_row_to_row: usize,
    pub from_image_to_image: usize,
}

impl TexelsInTheBytes {
    /// The first byte of every row, counted from the first texel.
    fn rows(self) -> impl Iterator<Item = usize> {
        (0..self.images as usize).flat_map(move |image| {
            (0..self.rows_of_an_image as usize).map(move |row| image * self.from_image_to_image + row * self.from_row_to_row)
        })
    }
}

/// What waits, the oldest first: the moment its list was put, the texture in plain memory.
#[derive(Default)]
struct Waiting<Rows> {
    in_order: VecDeque<(Moment, usize, Rows)>,
}

impl<Rows> Waiting<Rows> {
    const fn new() -> Self {
        Self { in_order: VecDeque::new() }
    }

    fn keep(&mut self, put_at: Moment, texture: usize, rows: Rows) {
        self.in_order.push_back((put_at, texture, rows));
    }

    /// Those whose lists have run, in the order kept: a later copy into the same rows is
    /// written after an earlier one.
    fn whose_lists_have_run(&mut self, run: Moment) -> Vec<Rows> {
        let mut have_run = Vec::new();
        while self.in_order.front().is_some_and(|(put_at, _, _)| *put_at <= run) {
            have_run.extend(self.in_order.pop_front().map(|(_, _, rows)| rows));
        }
        have_run
    }

    fn of_the_texture(&mut self, texture: usize) -> Vec<Rows> {
        let (of_it, others) = std::mem::take(&mut self.in_order)
            .into_iter()
            .partition(|(_, of, _)| *of == texture);
        self.in_order = others;
        of_it.into_iter().map(|(_, _, rows): (Moment, usize, Rows)| rows).collect()
    }

    fn waits_for(&self, texture: usize) -> bool {
        self.in_order.iter().any(|(_, of, _)| *of == texture)
    }
}

/// Buffers for whole textures whose list has run and whose bytes are written, by their size: the
/// game writes the same few textures every frame.
static SPARE: LazyLock<Mutex<HashMap<u64, Vec<(BufferHandle, usize)>>>> = LazyLock::new(Mutex::default);
/// Of one size: a texture's copies of the frames that wait at once.
const MOST_SPARE: usize = 4;

fn spare() -> MutexGuard<'static, HashMap<u64, Vec<(BufferHandle, usize)>>> {
    SPARE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A buffer of so many bytes no list names any more, and its bytes for the processor.
pub(super) fn a_spare_buffer(byte_count: u64) -> Option<(BufferHandle, usize)> {
    spare().get_mut(&byte_count)?.pop()
}

/// For each of these whether a later one writes the same whole texture.
fn are_written_over(whole: &[Option<usize>]) -> Vec<bool> {
    let later = |(place, of): (usize, &Option<usize>)| of.is_some() && whole[place + 1..].contains(of);
    whole.iter().enumerate().map(later).collect()
}

static WAITING: Mutex<Waiting<RowsToWrite>> = Mutex::new(Waiting::new());
/// Buffers whose rows were never written, because their texture went first.
static NOT_WRITTEN: GivenBackAfterLists = GivenBackAfterLists::new();
static KEPT: AtomicU64 = AtomicU64::new(0);
static WRITTEN: AtomicU64 = AtomicU64::new(0);
static WRITTEN_OVER: AtomicU64 = AtomicU64::new(0);
static TEXTURE_WENT_FIRST: AtomicU64 = AtomicU64::new(0);
static LOCKED_BEFORE_THE_LIST_RAN: AtomicU64 = AtomicU64::new(0);

/// How often a read back was asked, by where and of what. Not more kinds than
/// `KINDS_KEPT`: the rest is one row.
static ASKED_FROM: Mutex<BTreeMap<String, u64>> = Mutex::new(BTreeMap::new());
const KINDS_KEPT: usize = 32;
const OTHER_KINDS: &str = "other places and shapes";

fn counted_as(kinds: &BTreeMap<String, u64>, kind: String) -> String {
    if kinds.contains_key(&kind) || kinds.len() < KINDS_KEPT {
        kind
    } else {
        OTHER_KINDS.to_string()
    }
}

/// The game asks for rows of `rows`, a texture in plain memory, out of a texture of the
/// GPU; its copy function returns to `returns_to`.
pub(super) fn asked_from(returns_to: Option<usize>, rows: &TextureFacts) {
    let place = returns_to.map_or_else(|| "a place not followed".to_string(), super::places_of_passes::place_at_said);
    let kind = format!("{place}, format {}, {} by {}", rows.format.0, rows.width, rows.height);
    let mut asked = ASKED_FROM.lock().unwrap_or_else(PoisonError::into_inner);
    let kind = counted_as(&asked, kind);
    *asked.entry(kind).or_default() += 1;
}

fn waiting() -> MutexGuard<'static, Waiting<RowsToWrite>> {
    WAITING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The list of a copy into `texture`, a texture in plain memory, has just been put; `rows`
/// is what it writes.
///
/// # Safety
/// Each buffer was made for the caller and is named by that list alone; the rows are the
/// memory of `texture`, which stands until the game's release of it is heard here.
pub(super) unsafe fn keep(texture: ResourceObject, rows: Vec<RowsToWrite>) {
    let Some(started) = started() else { return };
    let put_at = started.queues.lists.moment();
    let mut waiting = waiting();
    for rows in rows {
        KEPT.fetch_add(1, Ordering::Relaxed);
        waiting.keep(put_at, texture.0, rows);
    }
}

/// Writes the rows of every copy whose list has run, and gives its buffer back.
pub fn write_those_whose_lists_have_run() {
    let Some(started) = started() else { return };
    let mut waiting = waiting();
    if waiting.in_order.is_empty() {
        return;
    }
    let have_run = waiting.whose_lists_have_run(started.lists_run_by_now());
    let whole: Vec<_> = have_run.iter().map(|rows| rows.whole_texture().map(|(memory, _)| memory)).collect();
    for (rows, is_written_over) in have_run.into_iter().zip(are_written_over(&whole)) {
        let counted = if is_written_over { &WRITTEN_OVER } else { &WRITTEN };
        counted.fetch_add(1, Ordering::Relaxed);
        // SAFETY: the buffer's bytes stand until it is given back, below; the rows are
        // memory of a texture the game has not released (it would have been taken out of
        // `waiting` under this lock); the list that wrote the buffer has run, and no other
        // names it. Each row lies inside the bytes the buffer was made with.
        unsafe {
            if !is_written_over {
                rows.write();
            }
            if let Some((_, byte_count)) = rows.whole_texture() {
                let mut spare = spare();
                let spare = spare.entry(byte_count).or_default();
                if spare.len() < MOST_SPARE {
                    spare.push((rows.buffer, rows.written_by_the_list));
                    continue;
                }
            }
            started.queue.library().give_back(rows.buffer.0);
        }
    }
    drop(waiting);
    NOT_WRITTEN.give_back_what_has_run();
}

/// The game locks `texture`, a texture in plain memory, for the CPU: its rows are written
/// if the lists have run.
pub(super) fn a_texture_is_locked(texture: ResourceObject) {
    write_those_whose_lists_have_run();
    if waiting().waits_for(texture.0) {
        LOCKED_BEFORE_THE_LIST_RAN.fetch_add(1, Ordering::Relaxed);
    }
}

/// The game gives `texture` back: nothing is written into its memory from now on.
pub(super) fn a_texture_is_given_back(texture: ResourceObject) {
    let of_it = waiting().of_the_texture(texture.0);
    for rows in of_it {
        TEXTURE_WENT_FIRST.fetch_add(1, Ordering::Relaxed);
        // SAFETY: made for the copy and named by its one list, which was put before it
        // was kept here.
        unsafe { NOT_WRITTEN.let_go(rows.buffer.0) };
    }
}

pub fn report() -> StageReport {
    let of = |counter: &AtomicU64| counter.load(Ordering::Relaxed);
    let asked_from = ASKED_FROM.lock().unwrap_or_else(PoisonError::into_inner);
    let asked_from = asked_from.iter().map(|(kind, count)| {
        (
            count_name_kept_once(format!("asked where the game's copy returns to {kind}")),
            *count,
        )
    });
    StageReport {
        name: "rows_read_back".to_string(),
        counts: [
            ("copies out of a texture of the GPU whose rows wait for their list", of(&KEPT)),
            ("rows written into the game's memory, their list having run", of(&WRITTEN)),
            ("not written: a later copy of the whole texture had run too", of(&WRITTEN_OVER)),
            ("not written: the game gave the texture back first", of(&TEXTURE_WENT_FIRST)),
            (
                "LOCKED FOR THE CPU BEFORE THE LIST OF A COPY INTO IT HAD RUN: the rows are as they were",
                of(&LOCKED_BEFORE_THE_LIST_RAN),
            ),
            ("waiting now", waiting().in_order.len() as u64),
        ]
        .into_iter()
        .chain(asked_from)
        .collect(),
        first_difference: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_given_once_their_list_has_run_and_in_the_order_kept() {
        let mut waiting = Waiting::new();
        waiting.keep(Moment(3), 1, "first");
        waiting.keep(Moment(3), 2, "second");
        waiting.keep(Moment(5), 1, "third");
        assert_eq!(waiting.whose_lists_have_run(Moment(2)), Vec::<&str>::new());
        assert_eq!(waiting.whose_lists_have_run(Moment(4)), vec!["first", "second"]);
        assert!(waiting.waits_for(1));
        assert_eq!(waiting.whose_lists_have_run(Moment(9)), vec!["third"]);
        assert!(!waiting.waits_for(1));
    }

    #[test]
    fn of_the_copies_of_one_whole_texture_the_last_is_written() {
        let whole = [Some(1), None, Some(2), Some(1), None];
        assert_eq!(are_written_over(&whole), [true, false, false, false, false]);
    }

    #[test]
    fn kinds_past_those_kept_are_counted_in_one_row() {
        let mut kinds = BTreeMap::new();
        for number in 0..KINDS_KEPT {
            kinds.insert(counted_as(&kinds, number.to_string()), 1);
        }
        assert_eq!(counted_as(&kinds, "7".to_string()), "7");
        assert_eq!(counted_as(&kinds, "one more".to_string()), OTHER_KINDS);
    }

    #[test]
    fn only_the_texels_of_the_copy_are_written_and_not_what_lies_between_its_rows() {
        let texels = TexelsInTheBytes {
            bytes_of_a_row: 8,
            rows_of_an_image: 2,
            images: 2,
            from_row_to_row: 20,
            from_image_to_image: 100,
        };
        assert_eq!(texels.rows().collect::<Vec<_>>(), vec![0, 20, 100, 120]);
    }

    #[test]
    fn what_waits_for_a_texture_that_goes_is_taken_out_and_the_rest_stays_in_order() {
        let mut waiting = Waiting::new();
        waiting.keep(Moment(1), 7, "of the seventh");
        waiting.keep(Moment(2), 8, "of the eighth");
        waiting.keep(Moment(3), 7, "of the seventh again");
        assert_eq!(waiting.of_the_texture(7), vec!["of the seventh", "of the seventh again"]);
        assert!(!waiting.waits_for(7));
        assert_eq!(waiting.whose_lists_have_run(Moment(9)), vec!["of the eighth"]);
    }
}
