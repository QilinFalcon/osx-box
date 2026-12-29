//! Cube-array sampling lowering (`emit::Options::cube_arrays`, `HAYT_CUBE_ARRAYS=1`).
//!
//! The console ISA uses a single 2D-array image dimension for both plain 2D
//! arrays and cube-map arrays, encoding cube-array coordinates as `(s, t, face
//! + 8 * cube)`. On Metal the bound descriptor is a `texturecube_array`, so
//! listed distant-light shaders convert `image_sample_lz` 2D-array accesses to
//! cube-array accesses (`kind == 9`).

use super::*;

/// First 16 lowercase hex digits of container BLAKE3 hashes for the point and
/// capsule distant-light volume pixel shaders (surface, atmospheric, underwater).
const PROGRAMS: [&str; 6] = [
    "55e52a40b5d79b20",
    "a885ba5d98ce46bf",
    "5d4389902b7a1230",
    "84d690628d0f4d29",
    "3418d12baef02f3c",
    "9ef4880c6edb2123",
];

/// Whether the container BLAKE3 prefix `hash` (16 hex digits) reads a cube array.
pub fn reads_cube_array(hash: &str) -> bool {
    PROGRAMS.contains(&hash)
}

impl Lower<'_> {
    /// Whether `name` on the console's 2D-array dimension should lower as a
    /// cube-array sample under [`Mac::cube_arrays`].
    pub(super) fn reads_cube_array(&self, name: &str) -> bool {
        self.x.mac.cube_arrays
            && matches!(self.x.native.stage, HwStage::Ps | HwStage::Cs)
            && name == "image_sample_lz"
    }

    /// Splits packed console cube-array layer `face + 8 * cube` into `(face, cube)` floats.
    pub(super) fn cube_of_layer(&mut self, layer: V) -> (V, V) {
        let (c, i32t, f32t) = (self.cur, self.s.t.i32, self.s.t.f32);
        let (three, seven) = (self.s.m.i32(3), self.s.m.i32(7));
        let n = self.s.m.cast(c, Cast::FpToUi, layer, i32t);
        let face = self.s.m.bin(c, Bin::And, n, seven);
        let cube = self.s.m.bin(c, Bin::LShr, n, three);
        (self.s.m.cast(c, Cast::UiToFp, face, f32t), self.s.m.cast(c, Cast::UiToFp, cube, f32t))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn six_unique_programs_read_cube_arrays() {
        for (n, hash) in PROGRAMS.iter().enumerate() {
            assert!(hash.len() == 16 && hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')), "{hash}");
            assert!(!PROGRAMS[..n].contains(hash), "{hash} duplicated");
            assert!(reads_cube_array(hash));
        }
        assert!(!reads_cube_array("55e52a40b5d79b21") && !reads_cube_array(""));
    }
}
