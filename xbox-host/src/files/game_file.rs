//! A file of the game with its light pack beside it (`asset-converter`): most packed pieces
//! are kept there in a form that costs next to nothing to unpack, and the disk under them in
//! the game's own file was given back, so that they read as zeros there. Of a texture pack the
//! beginning too, with the sizes of its textures, is other than in the game's file.
use crate::refusals::refuse;
use light_packs::originals::{Originals, may_have_a_hole};
use light_packs::{IN_TILES, Lies, LightPack, NotGiven, SourceFile, beginning_of, name_for};
use std::cell::RefCell;
use std::collections::HashMap;
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

struct Light {
    pack: LightPack,
    /// Read in place of what the file begins with; empty but for a texture pack.
    beginning: Vec<u8>,
    /// Made when the game first reads over a hole itself.
    originals: OnceLock<Originals>,
}

pub struct GameFile {
    file: File,
    name: String,
    light: Option<Arc<Light>>,
}

/// One for all who open the file: its records are many.
static OPENED: Mutex<Option<HashMap<PathBuf, Arc<Light>>>> = Mutex::new(None);

/// The second packer of the light packs is Apple's, and this is a Windows program: the macOS half unpacks.
fn unpacked_by_the_macos_half(packed: &[u8], bytes: &mut [u8]) -> bool {
    let mut words = host_native::UnpackLzBitmap {
        packed: packed.as_ptr(),
        packed_byte_count: packed.len() as u64,
        out: bytes.as_mut_ptr(),
        out_byte_count: bytes.len() as u64,
    };
    // SAFETY: the words of the entry, and both slices live through the call.
    unsafe { crate::native::enter(host_native::Entry::UnpackLzBitmap, &mut words) }
}

/// Nothing where there is none. Nothing is written: a pack that would have to be begun or
/// mended is not opened, since `LightPack::open` does both.
fn light(folder: &Path, name: &str, file: &File, has_a_beginning: bool) -> io::Result<Option<Arc<Light>>> {
    let mut opened = OPENED.lock().unwrap_or_else(PoisonError::into_inner);
    let opened = opened.get_or_insert_default();
    if let Some(light) = opened.get(&folder.join(name)) {
        return Ok(Some(Arc::clone(light)));
    }
    let byte_count = |end: &str| folder.join(format!("{name}.{end}")).metadata().map(|file| file.len());
    let (Ok(records), Ok(_)) = (byte_count("records"), byte_count("pieces")) else { return Ok(None) };
    const HEADER_BYTE_COUNT: u64 = 24;
    const RECORD_BYTE_COUNT: u64 = 40;
    if records < HEADER_BYTE_COUNT || !(records - HEADER_BYTE_COUNT).is_multiple_of(RECORD_BYTE_COUNT) {
        return Err(io::Error::other("the records of its light pack end in the middle of one"));
    }
    light_packs::packers::unpack_lzbitmap_with(unpacked_by_the_macos_half);
    let pack = LightPack::open(folder, name, SourceFile::of(&file.metadata()?)?)?;
    // Without it the game would ask for pieces by the words of its own file, which are not held.
    let beginning = if has_a_beginning { std::fs::read(beginning_of(folder, name))? } else { Vec::new() };
    let light = Arc::new(Light { pack, beginning, originals: OnceLock::new() });
    opened.insert(folder.join(name), Arc::clone(&light));
    Ok(Some(light))
}

#[cfg(unix)]
fn read(file: &File, bytes: &mut [u8], offset: u64) -> io::Result<()> {
    std::os::unix::fs::FileExt::read_exact_at(file, bytes, offset)
}

#[cfg(windows)]
fn read(file: &File, mut bytes: &mut [u8], mut offset: u64) -> io::Result<()> {
    while !bytes.is_empty() {
        match std::os::windows::fs::FileExt::seek_read(file, bytes, offset)? {
            0 => return Err(io::ErrorKind::UnexpectedEof.into()),
            count => {
                bytes = &mut bytes[count..];
                offset += count as u64;
            }
        }
    }
    Ok(())
}

impl GameFile {
    /// `path` as the game names it; `packs` is the folder of the light packs.
    pub fn open(path: &Path, packs: Option<&Path>) -> io::Result<Self> {
        Self::of(File::open(path)?, path, packs)
    }

    pub fn of(file: File, path: &Path, packs: Option<&Path>) -> io::Result<Self> {
        let name = name_for(&path.to_string_lossy());
        let is_a_texture_pack = path.extension().is_some_and(|end| end.eq_ignore_ascii_case("ttpf"));
        let folder = packs.map(|folder| if is_a_texture_pack { folder.join(IN_TILES) } else { folder.to_owned() });
        let light = folder.map_or(Ok(None), |folder| light(&folder, &name, &file, is_a_texture_pack))?;
        Ok(Self { file, name, light })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn has_a_light_pack(&self) -> bool {
        self.light.is_some()
    }

    /// The bytes as the file held them when the game was installed.
    pub fn read(&self, bytes: &mut [u8], offset: u64) -> io::Result<()> {
        read(&self.file, bytes, offset)?;
        self.fill(bytes, offset)
    }

    /// Puts what the file held into `bytes`, which were read at `offset`.
    pub fn fill(&self, bytes: &mut [u8], offset: u64) -> io::Result<()> {
        let Some(light) = &self.light else { return Ok(()) };
        if let Some(beginning) = light.beginning.get(offset as usize..) {
            let count = beginning.len().min(bytes.len());
            bytes[..count].copy_from_slice(&beginning[..count]);
        }
        if !may_have_a_hole(offset, bytes) {
            return Ok(());
        }
        let originals = light.originals.get_or_init(|| Originals::of(&light.pack));
        originals.fill(&light.pack, offset, bytes).map(drop).map_err(io::Error::other)
    }

    /// The unpacked bytes of `piece`; nothing where no light pack holds it, and the file does.
    pub fn give(&self, piece: light_packs::Piece, bytes: &mut [u8]) -> Option<Lies> {
        thread_local! {
            static ROOM: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
        }
        let light = self.light.as_ref()?;
        match ROOM.with_borrow_mut(|room| light.pack.give(piece, bytes, room)) {
            Ok(lies) => Some(lies),
            Err(NotGiven::NotHeld) => None,
            Err(NotGiven::Damaged) => {
                refuse("a piece of a light pack", format_args!("{} is damaged at {:#x}", self.name, piece.offset));
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use light_packs::Piece;
    use light_packs::originals::stream_of;

    #[test]
    fn a_file_with_a_hole_reads_as_it_did_and_nothing_is_begun_beside_it() {
        let folder = std::env::temp_dir().join(format!("host-game-file-{}", std::process::id()));
        let packs = folder.join("packs");
        std::fs::create_dir_all(&packs).unwrap();
        let mut state = 1_u32;
        let next = || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 24) as u8
        };
        let bytes: Vec<u8> = std::iter::repeat_with(next).take(20_000).collect();
        let stream = stream_of(&bytes).unwrap();
        let [path, other] = ["a.rpf", "b.rpf"].map(|name| folder.join(name));
        for path in [&path, &other] {
            std::fs::write(path, vec![0; stream.len()]).unwrap();
        }
        let piece = Piece { offset: 0, packed_byte_count: stream.len() as u32, byte_count: 20_000, packing: 1 };
        let name = name_for(&path.to_string_lossy());
        let source = SourceFile::of(&path.metadata().unwrap()).unwrap();
        LightPack::open(&packs, &name, source).unwrap().keep(piece, &bytes).unwrap();

        let file = GameFile::open(&path, Some(&packs)).unwrap();
        let (mut unpacked, mut read) = (vec![0; 20_000], vec![0; stream.len()]);
        assert_eq!(file.give(piece, &mut unpacked), Some(Lies::AsInTheFile));
        assert_eq!(file.give(Piece { offset: 16, ..piece }, &mut unpacked.clone()), None);

        file.read(&mut read, 0).unwrap();
        let without = GameFile::open(&other, Some(&packs)).unwrap().has_a_light_pack();
        let count = std::fs::read_dir(&packs).unwrap().count();
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(unpacked == bytes && read == stream);
        assert_eq!((without, count), (false, 2));
    }

    #[test]
    fn a_texture_pack_begins_as_its_light_pack_says_and_is_not_opened_without_that() {
        let folder = std::env::temp_dir().join(format!("host-texture-pack-{}", std::process::id()));
        let packs = folder.join(IN_TILES);
        std::fs::create_dir_all(&packs).unwrap();
        let path = folder.join("a.ttpf");
        std::fs::write(&path, [1; 40]).unwrap();
        let name = name_for(&path.to_string_lossy());
        LightPack::open(&packs, &name, SourceFile::of(&path.metadata().unwrap()).unwrap()).unwrap();
        let without = GameFile::open(&path, Some(&folder)).is_err();
        std::fs::write(beginning_of(&packs, &name), [2; 24]).unwrap();
        let file = GameFile::open(&path, Some(&folder)).unwrap();
        let read = |offset, count| {
            let mut bytes = vec![0; count];
            file.read(&mut bytes, offset).unwrap();
            bytes
        };
        let read = [read(0, 16), read(16, 16), read(24, 16)];
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(without);
        assert_eq!(read, [vec![2; 16], [[2; 8], [1; 8]].concat(), vec![1; 16]]);
    }
}
