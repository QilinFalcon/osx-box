//! What a title view becomes in the 24-byte descriptor slot the translated shaders read (SGA-LAYER-SPEC.md section 64): GPU address, texture id, metadata.
//! Input is the view's description as the engine gives it to the device (ten dwords); the memory lookup and the making of Metal views stay outside.
#![allow(dead_code)]
pub const INTEGER: u32 = 1 << 31;
pub const SIGNED: u32 = 1 << 30;
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Entry { pub address: u64, pub texture: u64, pub metadata: u64 }
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Buffer {
    /// From the start of the buffer, cut to its length.
    pub offset: u64,
    pub bytes: u64,
    /// The dword of the stride table (t255): element size, and the integer kind of a typed view.
    pub stride: u32,
    /// The format of a typed view: it needs a texture buffer; others take the stand-in's id.
    pub typed: Option<u32>,
}
/// Bytes of one element (block) of a format.
pub fn element(format: u32) -> Option<u64> { Some(match format { 1..=4 => 16, 5..=8 => 12, 9..=22 => 8, 23..=47 | 67 | 87..=93 | 116 | 117 | 189 | 191 => 4, 118..=120 => 3, 48..=59 | 68 | 69 | 85 | 86 | 115 => 2, 60..=65 | 190 => 1, 70..=72 | 79..=81 => 8, 73..=78 | 82..=84 | 94..=99 => 16, _ => return None }) }
pub fn integer(format: u32) -> u32 { match format { 3 | 7 | 12 | 17 | 25 | 30 | 36 | 42 | 50 | 57 | 62 => INTEGER, 4 | 8 | 14 | 18 | 32 | 38 | 43 | 52 | 59 | 64 => INTEGER | SIGNED, _ => 0 } }
/// A buffer view (dimension 1). Read views keep first element, count and stride from dword 4, write views from dword 2; the flags are dword 8.
pub fn buffer(words: &[u32; 10], write: bool, length: u64) -> Option<Buffer> {
    if words[1] != 1 { return None; }
    let at = if write { 2 } else { 4 };
    let (first, count, structure, raw) = (u64::from(words[at]) | u64::from(words[at + 1]) << 32, u64::from(words[at + 2]), words[at + 3], words[8] & 1 != 0);
    // A raw view counts in dwords, also if a structure stride is given.
    let known = element(words[0]);
    let unit = if raw { 4 } else if structure != 0 { structure.into() } else { known.unwrap_or(4) };
    let offset = first.wrapping_mul(unit).min(length);
    let typed = !raw && structure == 0;
    let table = if structure != 0 { u64::from(structure) } else if raw { 4 } else { known.unwrap_or(0) };
    Some(Buffer { offset, bytes: (count * unit).min(length - offset), stride: table.max(1) as u32 | if typed { integer(words[0]) } else { 0 }, typed: (typed && words[0] != 0).then_some(words[0]) })
}
/// `address`: of the first byte, with `left` bytes there without a gap. `texture`: of the typed view, or of the stand-in.
pub fn buffer_entry(b: &Buffer, address: u64, left: u64, texture: u64) -> Entry { Entry { address, texture, metadata: b.bytes.min(left).min(u32::MAX.into()) } }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { D2, D2Array, D2Samples, Cube, CubeArray, D3, D2SamplesArray }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Texture { pub kind: Kind, pub level: u32, pub levels: u32, pub slice: u32, pub slices: u32, /** f32 bits, counted from the view's first level: the slot's metadata. */ pub least_level: u32 }
/// A texture view of a texture with `mips` levels and `layers` layers (or depth). None: Metal has no such view (a cube with fewer than six layers).
pub fn texture(words: &[u32; 10], write: bool, mips: u32, layers: u32, volume: bool) -> Option<Texture> {
    let (mips, layers) = (mips.max(1), layers.max(1));
    let mut kind = match words[1] { 3 | 5 => Kind::D2Array, 6 => Kind::D2Samples, 7 => Kind::D2SamplesArray, 8 => Kind::D3, 9 => Kind::Cube, 10 => Kind::CubeArray, _ => Kind::D2 };
    if volume { kind = Kind::D3; }
    let w = &words[if write { 2 } else { 4 }..];
    let all = |n: u32| if n == 0 { u32::MAX } else { n };
    let (level, levels, slice, slices, least) = match (write, words[1]) {
        (true, 3 | 5) => (w[0], 1, w[1], all(w[2]), 0),
        (true, _) => (w[0], 1, 0, 1, 0),
        (false, 3) => (w[0], all(w[1]), w[2], all(w[3]), w[4]),
        (false, 5) => (w[0], all(w[1]), w[2], all(w[3]), w[5]),
        (false, 6) => (0, 1, 0, 1, 0),
        (false, 7) => (0, 1, w[0], all(w[1]), 0),
        (false, 9) => (w[0], all(w[1]), 0, 6, w[2]),
        (false, 10) => (w[0], all(w[1]), w[2], all(w[3]).saturating_mul(6), w[4]),
        (false, 4) => (w[0], all(w[1]), 0, 1, w[3]),
        (false, _) => (w[0], all(w[1]), 0, 1, w[2]),
    };
    let level = level.min(mips - 1);
    let levels = levels.min(mips - level);
    let slice = if volume { 0 } else { slice.min(layers - 1) };
    let left = layers - slice;
    let slices = match kind { Kind::D3 | Kind::D2 | Kind::D2Samples => 1, Kind::Cube | Kind::CubeArray if left < 6 => return None, Kind::Cube => 6, Kind::CubeArray => slices.min(left) / 6 * 6, _ => slices.min(left) }.max(1);
    let slices = if kind == Kind::CubeArray { slices.max(6) } else { slices };
    let clamp = f32::from_bits(least);
    let least_level = if clamp.is_finite() && clamp > 0.0 { (clamp - level as f32).max(0.0).to_bits() } else { 0 };
    Some(Texture { kind, level, levels, slice, slices, least_level })
}
pub fn texture_entry(t: &Texture, id: u64) -> Entry { Entry { address: 0, texture: id, metadata: t.least_level.into() } }
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn views_stay_inside_their_resource() {
        let mut s = 0x9e3779b97f4a7c15u64;
        let mut next = |n: u64| { s ^= s << 13; s ^= s >> 7; s ^= s << 17; (s >> 8) % n };
        for _ in 0..500_000 {
            let mut w: [u32; 10] = std::array::from_fn(|_| if next(6) == 0 { u32::MAX } else { next(12) as u32 });
            let (write, mips, layers, volume) = (next(2) == 0, 1 + next(12) as u32, 1 + next(20) as u32, next(8) == 0);
            w[1] = 2 + next(9) as u32;
            if let Some(t) = texture(&w, write, mips, layers, volume) { assert!(t.levels > 0 && t.level + t.levels <= mips && t.slices > 0 && t.slice + t.slices <= layers, "{w:?} {t:?} {mips} {layers}"); }
            w[1] = 1; w[0] = next(200) as u32;
            let length = next(1 << 20);
            let b = buffer(&w, write, length).unwrap();
            assert!(b.offset + b.bytes <= length && b.stride != 0);
        }
    }
    #[test]
    fn examples() {
        // A raw read view: 16 dwords from dword 8.
        assert_eq!(buffer(&[39, 1, 0x1688, 0, 8, 0, 16, 0, 1, 0], false, 4096), Some(Buffer { offset: 32, bytes: 64, stride: 4, typed: None }));
        // A typed write view of R32_UINT.
        assert_eq!(buffer(&[42, 1, 2, 0, 5, 0, 0, 0, 0, 0], true, 4096), Some(Buffer { offset: 8, bytes: 20, stride: 4 | INTEGER, typed: Some(42) }));
        // All levels from 2 on of a 2D texture with 10, clamped at 3.5.
        assert_eq!(texture(&[98, 4, 0x1688, 0, 2, u32::MAX, 0, 3.5f32.to_bits(), 0, 0], false, 10, 1, false), Some(Texture { kind: Kind::D2, level: 2, levels: 8, slice: 0, slices: 1, least_level: 1.5f32.to_bits() }));
    }
}
/// A sampler in Metal's own numbers (MTLSamplerMinMagFilter, MipFilter, AddressMode, CompareFunction, ReductionMode, BorderColor). Its slot is (sampler id, 0, 0); the bias sits in the sampler.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sampler { pub min: u64, pub mag: u64, pub mip: u64, pub address: [u64; 3], pub compare: u64, pub reduction: u64, pub anisotropy: u64, pub least: f32, pub most: f32, pub bias: f32, pub border: u64 }
/// From the console's 27 words, as the engine gives them: 1, 2 filters (0 point, 1 linear, 2 and 3 anisotropic), 3 mip filter (0 none, 1 point, 2 linear), 5 mode (1 minimum, 2 maximum), 6 to 8 address modes, 9 to 11 LOD range and bias, 13 anisotropy, 16 comparison, 17 to 20 border colour.
pub fn sampler(w: &[u32; 27]) -> Sampler {
    let f = |i: usize| f32::from_bits(w[i]);
    let finite = |v: f32, other: f32| if v.is_nan() { other } else { v.clamp(f32::MIN, f32::MAX) };
    let aniso = w[1] >= 2 || w[2] >= 2;
    let linear = |x: u32| u64::from(aniso || x == 1);
    let reduction = match w[5] { 1 => 1, 2 => 2, _ => 0 };
    let (min, mag) = (linear(w[2]), linear(w[1]));
    let least = finite(f(9), 0.0);
    // Metal does minimum and maximum only with linear filters throughout.
    let mip = if w[3] == 2 || (reduction != 0 && min == 1 && mag == 1) { 2 } else { 1 };
    let address = |m: u32| match m { 1 => 2, 2 => 3, 4 => 5, 5 => 1, _ => 0 };
    let bias = f(11);
    let white = f(17) >= 0.5 && (f(20) >= 0.5 || (f(18) < 0.5 && f(19) < 0.5));
    Sampler {
        min, mag, mip, address: [address(w[6]), address(w[7]), address(w[8])],
        // Only a real test (less to greater-or-equal) makes a comparison sampler; minimum and maximum exclude it.
        compare: if reduction == 0 && (2..=7).contains(&w[16]) { u64::from(w[16]) - 1 } else { 0 },
        reduction, anisotropy: if aniso { w[13].clamp(1, 16).into() } else { 1 },
        // Without a mip filter only the first level of the range is read.
        least, most: if w[3] == 0 { least } else { finite(f(10), least).max(least) },
        bias: if bias.is_nan() { 0.0 } else { (bias.clamp(-16.0, 1023.0 / 64.0) * 64.0).round() / 64.0 },
        border: if white { 2 } else if f(20) >= 0.5 { 1 } else { 0 },
    }
}
/// For C (replay.mm).
#[repr(C)]
pub struct Seen { offset: u64, bytes: u64, stride: u32, typed: u32, has: u32 }
/// # Safety
/// `words` points to ten dwords.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn own_buffer(words: *const [u32; 10], write: bool, length: u64) -> Seen {
    match buffer(unsafe { &*words }, write, length) { Some(b) => Seen { offset: b.offset, bytes: b.bytes, stride: b.stride, typed: b.typed.unwrap_or(0), has: 1 }, None => Seen { offset: 0, bytes: 0, stride: 0, typed: 0, has: 0 } }
}
#[unsafe(no_mangle)]
pub extern "C" fn own_entry(bytes: u64, address: u64, left: u64, texture: u64) -> Entry { buffer_entry(&Buffer { bytes, ..Default::default() }, address, left, texture) }
