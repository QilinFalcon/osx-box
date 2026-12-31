//! Reads pieces and brings them to where the game wants them, on threads of its own: the
//! oldest first over all queues, since the game marks none as urgent.
use super::game_file::GameFile;
use super::unpacking::{NotUnpacked, Packing, unpack};
use crate::memory::{Bytes, history};
use light_packs::Lies;
use rayon::{ThreadPool, ThreadPoolBuilder};
use std::cell::RefCell;
use std::io;
use std::sync::{Arc, LazyLock};

/// # Safety
/// The memory is there, and only one request uses it: the game leaves it alone until it is told.
unsafe fn memory<'a>(place: Bytes) -> &'a mut [u8] {
    // SAFETY: as the caller says.
    unsafe { std::slice::from_raw_parts_mut(std::ptr::with_exposed_provenance_mut(place.at as usize), place.count as usize) }
}

pub enum Source {
    File { file: Arc<GameFile>, offset: u64 },
    Memory(Bytes),
}

impl std::fmt::Display for Source {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::File { file, offset } => write!(formatter, "{} at {offset:#x}", file.name()),
            Self::Memory(place) => write!(formatter, "memory at {:#x}", place.at),
        }
    }
}

pub struct Piece {
    pub source: Source,
    pub packed_byte_count: usize,
    pub packing: Packing,
    /// One behind the other in the piece, wherever they lie.
    pub targets: Vec<Bytes>,
}

#[derive(Debug)]
pub struct Brought {
    pub targets: Vec<Bytes>,
    pub lies: Lies,
}

#[derive(Debug, thiserror::Error)]
pub enum NotBrought {
    #[error("the file could not be read: {0}")]
    Unread(#[from] io::Error),
    #[error(transparent)]
    Packed(#[from] NotUnpacked),
}

/// Room of this thread's, kept from piece to piece.
fn with_room<Answer>(
    room: &'static std::thread::LocalKey<RefCell<Vec<u8>>>,
    byte_count: usize,
    what: impl FnOnce(&mut [u8]) -> Answer,
) -> Answer {
    room.with_borrow_mut(|room| {
        if room.len() < byte_count {
            room.resize(byte_count, 0);
        }
        what(&mut room[..byte_count])
    })
}

thread_local! {
    static PACKED: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static UNPACKED: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

impl Piece {
    /// `unpack` fills the whole piece, wherever its parts lie.
    fn unpacked(&self, unpack: impl FnOnce(&mut [u8]) -> Result<(), NotBrought>) -> Result<(), NotBrought> {
        // SAFETY: the game's memory for this request, used by nobody until it ends.
        let targets = self.targets.iter().map(|target| unsafe { memory(*target) });
        if let [target] = &self.targets[..] {
            // SAFETY: as above.
            return unpack(unsafe { memory(*target) });
        }
        let byte_count = self.targets.iter().map(|target| target.count as usize).sum();
        with_room(&UNPACKED, byte_count, |bytes| {
            unpack(bytes)?;
            let mut rest = &*bytes;
            for target in targets {
                let (part, behind) = rest.split_at(target.len());
                target.copy_from_slice(part);
                rest = behind;
            }
            Ok(())
        })
    }

    fn bring(&self) -> Result<Lies, NotBrought> {
        let mut lies = Lies::AsInTheFile;
        match &self.source {
            // SAFETY: the game's bytes, which it leaves alone as well.
            Source::Memory(place) => self.unpacked(|bytes| Ok(unpack(self.packing, unsafe { memory(*place) }, bytes)?)),
            Source::File { file, offset } if self.packing == Packing::Not => {
                let mut offset = *offset;
                for target in &self.targets {
                    // SAFETY: as in `unpacked`.
                    file.read(unsafe { memory(*target) }, offset)?;
                    offset += target.count;
                }
                Ok(())
            }
            Source::File { file, offset } => self.unpacked(|bytes| {
                let piece = light_packs::Piece {
                    offset: *offset,
                    packed_byte_count: self.packed_byte_count as u32,
                    byte_count: bytes.len() as u32,
                    packing: self.packing.word(),
                };
                if let Some(given) = file.give(piece, bytes) {
                    lies = given;
                    return Ok(());
                }
                with_room(&PACKED, self.packed_byte_count, |packed| {
                    file.read(packed, *offset)?;
                    Ok(unpack(self.packing, packed, bytes)?)
                })
            }),
        }?;
        Ok(lies)
    }

    /// `begins` is called for each target before its bytes come and may wait, `ended` when all are
    /// there; both on a thread of the reader's.
    pub fn bring_later(self, begins: fn(Bytes), ended: impl FnOnce(Result<Brought, NotBrought>) + Send + 'static) {
        READERS.spawn_fifo(move || {
            for target in &self.targets {
                begins(*target);
                history::note(*target, history::Done::ReadBegins(self.source.to_string()));
            }
            let brought = self.bring();
            self.targets.iter().for_each(|target| history::note(*target, history::Done::ReadEnded));
            ended(brought.map(|lies| Brought { targets: self.targets, lies }));
        });
    }
}

/// As many as WinMac had at work on a Mac of up to twelve cores. One for each core would take
/// the cores from the threads a frame waits for, whenever the player drives fast.
const READER_COUNT: usize = 4;

static READERS: LazyLock<ThreadPool> = LazyLock::new(|| {
    let pool = ThreadPoolBuilder::new().num_threads(READER_COUNT).thread_name(|number| format!("reader {number}")).build();
    pool.expect("threads for reading can be started")
});

#[cfg(test)]
mod tests {
    use super::super::unpacking::tests::deflated;
    use super::*;

    #[test]
    fn a_piece_is_brought_to_all_its_places_from_a_file_and_from_memory() {
        let text: Vec<u8> = (0..70_000_u32).map(|number| (number / 5) as u8).collect();
        let mut packed = deflated(&text);
        let path = std::env::temp_dir().join(format!("host-reader-{}", std::process::id()));
        std::fs::write(&path, [&b"before"[..], &packed, &text].concat()).unwrap();
        let file = Arc::new(GameFile::open(&path, None).unwrap());
        std::fs::remove_file(&path).unwrap();
        let of_file = |offset: usize| Source::File { file: Arc::clone(&file), offset: offset as u64 };
        let place = |bytes: &mut [u8]| Bytes { at: bytes.as_mut_ptr().expose_provenance() as u64, count: bytes.len() as u64 };
        let in_memory = Source::Memory(place(&mut packed));
        for (source, packing) in
            [(of_file(6), Packing::Deflated), (of_file(6 + packed.len()), Packing::Not), (in_memory, Packing::Deflated)]
        {
            let (mut first, mut second) = (vec![0; 65_536], vec![0; text.len() - 65_536]);
            let targets = vec![place(&mut first), place(&mut second)];
            Piece { source, packed_byte_count: packed.len(), packing, targets }.bring().unwrap();
            assert!([first, second].concat() == text);
        }
        let past_the_end = Piece { source: of_file(1 << 30), packed_byte_count: 4, packing: Packing::Deflated, targets: Vec::new() };
        assert!(matches!(past_the_end.bring(), Err(NotBrought::Unread(_))));
    }
}
