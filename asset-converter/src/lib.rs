//! The game's packed data, kept in a form that costs next to nothing to unpack.
//!
//! The console unpacks zlib and BCPack in hardware; a Mac does it on the cores the game needs.
//! A light pack holds, for one file of the game, pieces of it unpacked and packed again with
//! LZ4 or with Apple's LZBITMAP (`packers`: each piece says which). A piece is named by what the game asks for: where it lies in its file, its two sizes
//! and how it is packed there. So nothing of the file's own order need be known, and a piece
//! that is not held yet is read as before and may be kept then.
//!
//! On the disk a light pack is two files that only grow: the pieces, and a record for each,
//! written after its piece. The game's files are never
//! changed by it; the converter can give back the disk under what is held (`originals`).
#[cfg(feature = "originals")]
pub mod originals;
pub mod packers;
mod pieces;

use std::path::{Path, PathBuf};

pub use packers::{Packed, Packer, packed};
pub use pieces::{Lies, LightPack, NotGiven, Piece, SourceFile};

/// The folder, inside that of the light packs, of the texture packs' own.
pub const IN_TILES: &str = "in-tiles";

/// What the game reads in place of the beginning of a texture pack whose light pack is `name` in
/// `folder`: the textures have other sizes there (`converting` of the converter). It is written when
/// every piece is held, so a pack that has one is whole.
pub fn beginning_of(folder: &Path, name: &str) -> PathBuf {
    folder.join(format!("{name}.beginning"))
}

/// The name of the light pack of a file of the game, by its path in the game's folder: the
/// same whichever way the path is written.
pub fn name_for(path: &str) -> String {
    let path = path.split_once(':').map_or(path, |(_, path)| path);
    let parts = path.split(['/', '\\']).filter(|part| !matches!(*part, "" | "."));
    parts.map(str::to_ascii_lowercase).collect::<Vec<_>>().join("+")
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_file_has_one_name_whichever_way_its_path_is_written() {
        for path in ["G:\\.\\data\\ttdb\\Peds.ttpf", "data/ttdb/peds.ttpf", "/data/ttdb/peds.ttpf"] {
            assert_eq!(super::name_for(path), "data+ttdb+peds.ttpf");
        }
    }
}
