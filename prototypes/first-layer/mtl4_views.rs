//! The format and channel order of a texture view (SGA-LAYER-SPEC.md sections 64, 75), and mtl4_entries.rs for C. Kept beside mtl4_entries.rs because that file is also part of the recorder's build.
#[path = "mtl4_entries.rs"]
mod entries;
pub use entries::*;
/// Bytes of a texel of a Metal pixel format, 0 for block formats.
fn texel(f: u32) -> u32 { match f { 1..=14 => 1, 20..=43 | 250 => 2, 53..=93 | 252 => 4, 103..=115 => 8, 123..=125 => 16, _ => 0 } }
/// A view keeps the texture's own format when that is a depth format, when the view names none, or when texels would change size.
pub fn view_format(of: u32, asks: u32) -> u32 { let (a, b) = (texel(of), texel(asks)); if asks == 0 || matches!(of, 250 | 252 | 253 | 260 | 261) || (a != 0 && b != 0 && a != b) { of } else { asks } }
/// MTLTextureSwizzle per channel, red in the low byte. `mapping`: D3D12's, three bits a channel (0 to 3 a channel of the texture, 4 zero, 5 one), 0 = as it is. `no_alpha`: a format without alpha kept in one that has it.
pub fn swizzle(format: u32, mapping: u32, no_alpha: bool) -> u32 {
    let mut own = if format == 42 { [3, 4, 5, 2] } else { [2, 3, 4, 5] };
    if no_alpha && matches!(format, 80 | 81) { own[3] = 1; }
    let m = if mapping == 0 { 0x1688 } else { mapping };
    (0..4).fold(0, |all, c| all | match m >> (3 * c) & 7 { s @ 0..=3 => own[s as usize], 4 => 0, 5 => 1, _ => own[c as usize] } << (8 * c))
}
#[repr(C)]
pub struct SeenTexture { kind: u32, level: u32, levels: u32, slice: u32, slices: u32, least: u32, has: u32 }
/// # Safety
/// `words` points to ten dwords.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn own_texture(words: *const [u32; 10], write: bool, mips: u32, layers: u32, volume: bool) -> SeenTexture {
    match texture(unsafe { &*words }, write, mips, layers, volume) {
        Some(t) => SeenTexture { kind: match t.kind { Kind::D2 => 2, Kind::D2Array => 3, Kind::D2Samples => 4, Kind::Cube => 5, Kind::CubeArray => 6, Kind::D3 => 7, Kind::D2SamplesArray => 8 }, level: t.level, levels: t.levels, slice: t.slice, slices: t.slices, least: t.least_level, has: 1 },
        None => SeenTexture { kind: 0, level: 0, levels: 0, slice: 0, slices: 0, least: 0, has: 0 },
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn own_view_format(of: u32, asks: u32) -> u32 { view_format(of, asks) }
#[unsafe(no_mangle)]
pub extern "C" fn own_swizzle(format: u32, mapping: u32, no_alpha: u32) -> u32 { swizzle(format, mapping, no_alpha != 0) }
