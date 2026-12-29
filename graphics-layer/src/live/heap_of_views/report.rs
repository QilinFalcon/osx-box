//! The counts of the heap of views, and its report.
#[allow(clippy::wildcard_imports)]
use super::*;

pub(super) static MADE: [AtomicU64; RecordSaid::KIND_NAMES.len()] = [const { AtomicU64::new(0) }; RecordSaid::KIND_NAMES.len()];
pub(super) static MADE_WITH_MARK: [AtomicU64; Mark::COUNT] = [const { AtomicU64::new(0) }; Mark::COUNT];
pub(super) static COPIED_BY_FILLS_WITH_MARK: [AtomicU64; Mark::COUNT] = [const { AtomicU64::new(0) }; Mark::COUNT];
pub(super) static REFUSED: [AtomicU64; NotStaged::ALL.len()] = [const { AtomicU64::new(0) }; NotStaged::ALL.len()];
pub(super) static REFUSED_BY_MARK: [AtomicU64; Mark::COUNT] = [const { AtomicU64::new(0) }; Mark::COUNT];
pub(super) static STAGED_OVER_NOTHING_BY_MARK: [AtomicU64; Mark::COUNT] = [const { AtomicU64::new(0) }; Mark::COUNT];
pub(super) static COPIED: AtomicU64 = AtomicU64::new(0);
pub(super) static HEARD_WITHOUT_A_HEAP: AtomicU64 = AtomicU64::new(0);
pub(super) static KEPT_FOR_THE_HEAP: AtomicU64 = AtomicU64::new(0);
pub(super) static FILLS_HEARD_WITHOUT_A_HEAP: AtomicU64 = AtomicU64::new(0);
pub(super) static NO_ROOM_OUTSIDE: AtomicU64 = AtomicU64::new(0);
pub(super) static NOT_WRITTEN: AtomicU64 = AtomicU64::new(0);
pub(super) static FILLS_HEARD: AtomicU64 = AtomicU64::new(0);
pub(super) static FILLS_THAT_LEFT_A_CLEAN_TABLE: AtomicU64 = AtomicU64::new(0);
pub(super) static COPIES_WHOSE_RECORD_IS_NOT_THE_SOURCES: AtomicU64 = AtomicU64::new(0);
pub(super) static ENTRIES_OF_TEXTURES_WRITTEN_AGAIN: AtomicU64 = AtomicU64::new(0);
pub(super) static SLOTS_WHOSE_MEMORY_WENT: AtomicU64 = AtomicU64::new(0);

pub(super) fn count(counter: &AtomicU64) {
    counter.fetch_add(1, Ordering::Relaxed);
}

/// Nothing while the heap is off. Every row in capitals must read 0.
pub fn report() -> Option<StageReport> {
    ON.get()?;
    let of = |counter: &AtomicU64| counter.load(Ordering::Relaxed);
    let mut counts = vec![
        ("the layer has its heap (1) or not (0)", u64::from(BOOK.get().is_some())),
        (
            "ERROR: records heard while the layer had no heap, and more than are kept for it",
            of(&HEARD_WITHOUT_A_HEAP),
        ),
        (
            "ERROR: fills and builds of table objects heard while the layer had no heap",
            of(&FILLS_HEARD_WITHOUT_A_HEAP),
        ),
        (
            "records and copies heard before the layer had its heap, kept for it",
            of(&KEPT_FOR_THE_HEAP),
        ),
        ("ERROR: no room for a record that lies in no heap", of(&NO_ROOM_OUTSIDE)),
        ("ERROR: slots the heap would not take an entry at", of(&NOT_WRITTEN)),
        (
            "ERROR: slots of a table that hold another record than the one read as their source (they read as the game's empty record of the entry's kind)",
            of(&COPIES_WHOSE_RECORD_IS_NOT_THE_SOURCES),
        ),
        ("records heard being copied by the game's two calls", of(&COPIED)),
        ("fills and builds of table objects heard", of(&FILLS_HEARD)),
        ("of them: left a clean table", of(&FILLS_THAT_LEFT_A_CLEAN_TABLE)),
        (
            "entries of textures written again when their texture changed",
            of(&ENTRIES_OF_TEXTURES_WRITTEN_AGAIN),
        ),
        (
            "slots that showed bytes of memory that went, and show none since",
            of(&SLOTS_WHOSE_MEMORY_WENT),
        ),
        (
            "slots that are a view's own and of no shape known (programs that take views by number are refused), now",
            u64::from(own_slots_of_no_known_shape().min(u32::MAX - 1)),
        ),
    ];
    let [slots, shown, entries] = textures::locked().counts();
    counts.extend([
        ("slots that are a view of a texture of an owner, now", slots),
        ("textures of owners that a slot shows, now", shown),
        ("textures of owners that show something, now", entries),
    ]);
    for (kind, made) in RecordSaid::KIND_NAMES.iter().zip(&MADE) {
        counts.push((count_name_kept_once(format!("records heard being made: {kind}")), of(made)));
    }
    for code in 0..Mark::COUNT {
        let name = Mark::of_code(code as u8).name();
        for (what, counted) in [
            ("records made, marked", &MADE_WITH_MARK[code]),
            ("slots copied by fills, marked", &COPIED_BY_FILLS_WITH_MARK[code]),
            ("stages refused for a table with a slot marked", &REFUSED_BY_MARK[code]),
            (
                "tables staged whose slot reads nothing in place of what is marked",
                &STAGED_OVER_NOTHING_BY_MARK[code],
            ),
        ] {
            if of(counted) != 0 {
                counts.push((count_name_kept_once(format!("{what}: {name}")), of(counted)));
            }
        }
    }
    for (reason, refused) in NotStaged::ALL.iter().zip(&REFUSED) {
        if of(refused) != 0 {
            counts.push((count_name_kept_once(format!("stages refused: {}", reason.name())), of(refused)));
        }
    }
    slots_of_another_record::rows(&mut counts);
    super::super::root_buffers_in_the_heap::rows(&mut counts);
    Some(StageReport {
        name: NAME.to_string(),
        counts,
        first_difference: BOOK_NOT_MADE.get().map(|why| format!("the heap was not made: {why:?}")),
    })
}
