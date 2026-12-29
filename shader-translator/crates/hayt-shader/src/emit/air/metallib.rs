//! Minimal `MTLB` v2.8 container writer and `"HAIR"` direct-AIR envelope.
//!
//! Format verified directly against Apple Metal (`newLibraryWithData:` and
//! `newComputePipelineStateWithFunction:` on Apple Silicon macOS 27):
//! - 88-byte `MTLB` v2.8 header (`version = 0x8001, 2, 0x0008, 0x8100, type = 15`)
//! - Function list with one kernel entry (`NAME`, `TYPE`, `HASH = sha256(wrapped_bc)`,
//!   `MDSZ`, `OFFT = [0, 0, 0]`, `VERS = [2, 7, 3, 2]`, `ENDT`) matching `xcrun metallib`
//! - Minimal header extension terminator (`ENDT`), empty public/private metadata
//!   (`size = 4, ENDT`), and 20-byte LLVM bitcode wrapper padded to 16-byte alignment.
//! - Zero `RLST`/`UUID`/`SYMTAB` bloat required by Metal's loader.

/// 4-byte little-endian magic identifying a direct-AIR envelope sent to the
/// Metal bridge (`bridge/metal/bridge-pipelines.h` checks this before MSC).
pub const HAIR_MAGIC: [u8; 4] = *b"HAIR";

/// Shader stage mapped to exact `MTLB` v2.8 `TYPE` bytes and reflection JSON names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageKind {
    Vertex,
    Fragment,
    Compute,
    Mesh,
}

impl StageKind {
    pub fn mtlb_type(self) -> u8 {
        match self {
            StageKind::Vertex => 0x00,
            StageKind::Fragment => 0x01,
            StageKind::Compute => 0x02,
            StageKind::Mesh => 0x07,
        }
    }

    pub fn json_name(self) -> &'static str {
        match self {
            StageKind::Vertex => "Vertex",
            StageKind::Fragment => "Fragment",
            StageKind::Compute => "Compute",
            StageKind::Mesh => "Mesh",
        }
    }
}

/// Wraps a raw LLVM `VERSION=2` AIR 2.7 compute bitcode module in a minimal `MTLB` v2.8 container.
pub fn build_mtlb(bitcode: &[u8], entry: &str) -> Vec<u8> {
    build_mtlb_for(bitcode, entry, StageKind::Compute)
}

/// Wraps a raw LLVM `VERSION=2` AIR 2.7 bitcode module for `stage` in a minimal `MTLB` v2.8 container.
pub fn build_mtlb_for(bitcode: &[u8], entry: &str, stage: StageKind) -> Vec<u8> {
    let bc_pad = (4 - (bitcode.len() & 3)) & 3;
    let body_len = bitcode.len() + bc_pad;
    let wrap_unpadded = 20 + body_len;
    // Apple's gpuarchiver requires the wrapped bitcode section length to be 16-byte aligned.
    let wrap_pad = (16 - (wrap_unpadded & 15)) & 15;
    let wrap_len = wrap_unpadded + wrap_pad;

    let mut wrapped = Vec::with_capacity(wrap_len);
    wrapped.extend_from_slice(&0x0b17_c0deu32.to_le_bytes());
    wrapped.extend_from_slice(&0u32.to_le_bytes()); // version
    wrapped.extend_from_slice(&20u32.to_le_bytes()); // header offset
    wrapped.extend_from_slice(&(body_len as u32).to_le_bytes());
    wrapped.extend_from_slice(&0xffff_ffffu32.to_le_bytes()); // cpu type
    wrapped.extend_from_slice(bitcode);
    wrapped.resize(wrap_len, 0);

    let digest = sha256(&wrapped);

    let mut entry_tags = Vec::with_capacity(140);
    // NAME (NUL-terminated)
    push_tag(&mut entry_tags, b"NAME", &[entry.as_bytes(), &[0]].concat());
    // TYPE (0 = vertex, 1 = fragment, 2 = compute kernel, 7 = mesh)
    push_tag(&mut entry_tags, b"TYPE", &[stage.mtlb_type()]);
    // HASH (SHA-256 of wrapped + 16-byte-padded bitcode)
    push_tag(&mut entry_tags, b"HASH", &digest);
    // MDSZ (wrapped bitcode length)
    push_tag(&mut entry_tags, b"MDSZ", &(wrap_len as u64).to_le_bytes());
    // OFFT (public, private, bitcode offsets relative to section starts)
    let offt = [0u8; 24];
    entry_tags.extend_from_slice(b"OFFT");
    entry_tags.extend_from_slice(&24u16.to_le_bytes());
    entry_tags.extend_from_slice(&offt);
    // VERS (AIR 2.7, Metal 3.2)
    let vers: [u16; 4] = [2, 7, 3, 2];
    let mut vers_bytes = [0u8; 8];
    for (i, v) in vers.into_iter().enumerate() {
        vers_bytes[i * 2..i * 2 + 2].copy_from_slice(&v.to_le_bytes());
    }
    push_tag(&mut entry_tags, b"VERS", &vers_bytes);
    entry_tags.extend_from_slice(b"ENDT");

    let entry_size = (4 + entry_tags.len()) as u32;
    // In Apple's MTLB layout, fl_size equals entry_size (excluding the 4-byte func_count).
    let fl_size = u64::from(entry_size);
    let hdr_ext = b"ENDT";
    // Match `xcrun metallib`: length prefix is 4 (size of `ENDT`), not 8.
    let empty_meta = [4u8, 0, 0, 0, b'E', b'N', b'D', b'T'];

    let fl_off = 88u64;
    let pub_off = fl_off + 4 + fl_size + hdr_ext.len() as u64;
    let priv_off = pub_off + empty_meta.len() as u64;
    let bc_off = priv_off + empty_meta.len() as u64;
    let total = bc_off + wrap_len as u64;

    let mut out = Vec::with_capacity(total as usize);
    out.extend_from_slice(b"MTLB");
    out.extend_from_slice(&0x8001u16.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&0x0008u16.to_le_bytes());
    out.extend_from_slice(&0x8100u16.to_le_bytes());
    out.extend_from_slice(&15u32.to_le_bytes());
    out.extend_from_slice(&total.to_le_bytes());
    out.extend_from_slice(&fl_off.to_le_bytes());
    out.extend_from_slice(&fl_size.to_le_bytes());
    out.extend_from_slice(&pub_off.to_le_bytes());
    out.extend_from_slice(&(empty_meta.len() as u64).to_le_bytes());
    out.extend_from_slice(&priv_off.to_le_bytes());
    out.extend_from_slice(&(empty_meta.len() as u64).to_le_bytes());
    out.extend_from_slice(&bc_off.to_le_bytes());
    out.extend_from_slice(&(wrap_len as u64).to_le_bytes());
    debug_assert_eq!(out.len(), 88);

    out.extend_from_slice(&1u32.to_le_bytes()); // function count = 1
    out.extend_from_slice(&entry_size.to_le_bytes());
    out.extend_from_slice(&entry_tags);
    out.extend_from_slice(hdr_ext);
    out.extend_from_slice(&empty_meta);
    out.extend_from_slice(&empty_meta);
    out.extend_from_slice(&wrapped);
    debug_assert_eq!(out.len() as u64, total);
    out
}

/// Wraps an `MTLB` payload in the 16-byte `"HAIR"` envelope consumed by
/// `convert_as_ex` in `bridge/metal/bridge-pipelines.h` to bypass
/// `libmetalirconverter.dylib` completely.
pub fn wrap_hair(entry: &str, tg_size: [u32; 3], mtlb: &[u8]) -> Vec<u8> {
    let extra = format!(",\"state\":{{\"tg_size\":[{},{},{}]}}", tg_size[0], tg_size[1], tg_size[2]);
    wrap_hair_for(entry, StageKind::Compute, &extra, mtlb)
}

/// Wraps an `MTLB` payload for any `StageKind` with caller-supplied JSON fields
/// (e.g. `, "vertex_inputs":[...]` for Vertex or `, "state":{"tg_size":[...]}` for Compute/Mesh).
pub fn wrap_hair_for(entry: &str, stage: StageKind, extra_json: &str, mtlb: &[u8]) -> Vec<u8> {
    let json = format!(
        "{{\"EntryPoint\":\"{entry}\",\"ShaderType\":\"{}\"{extra_json}}}",
        stage.json_name()
    );
    let elen = entry.len() as u32;
    let jlen = json.len() as u32;
    let mlen = mtlb.len() as u32;
    let mut out = Vec::with_capacity(16 + entry.len() + json.len() + mtlb.len());
    out.extend_from_slice(&HAIR_MAGIC);
    out.extend_from_slice(&elen.to_le_bytes());
    out.extend_from_slice(&jlen.to_le_bytes());
    out.extend_from_slice(&mlen.to_le_bytes());
    out.extend_from_slice(entry.as_bytes());
    out.extend_from_slice(json.as_bytes());
    out.extend_from_slice(mtlb);
    out
}

fn push_tag(out: &mut Vec<u8>, tag: &[u8; 4], payload: &[u8]) {
    out.extend_from_slice(tag);
    out.extend_from_slice(&(payload.len() as u16).to_le_bytes());
    out.extend_from_slice(payload);
}

/// Minimal pure-Rust FIPS 180-4 SHA-256 (avoids adding external deps to `hayt-shader`).
pub(crate) fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64) * 8;
    let mut padded = Vec::with_capacity((data.len() + 9 + 63) & !63);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(chunk[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = [0u8; 32];
    for (i, word) in h.into_iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_fips_vector() {
        let h = sha256(b"abc");
        let hex: String = h.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            hex,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn mtlb_header_and_hair_envelope_roundtrip() {
        let bc = b"BC\xc0\xde\x01\x02\x03\x04\x05";
        let mtlb = build_mtlb(bc, "main");
        assert_eq!(&mtlb[0..4], b"MTLB");
        let total = u64::from_le_bytes(mtlb[16..24].try_into().unwrap());
        assert_eq!(total as usize, mtlb.len());
        let fl_off = u64::from_le_bytes(mtlb[24..32].try_into().unwrap()) as usize;
        let fl_size = u64::from_le_bytes(mtlb[32..40].try_into().unwrap()) as usize;
        let pub_off = u64::from_le_bytes(mtlb[40..48].try_into().unwrap()) as usize;
        let bc_off = u64::from_le_bytes(mtlb[72..80].try_into().unwrap()) as usize;
        let bc_len = u64::from_le_bytes(mtlb[80..88].try_into().unwrap()) as usize;
        let entry_size = u32::from_le_bytes(mtlb[fl_off + 4..fl_off + 8].try_into().unwrap()) as usize;
        assert_eq!(fl_off, 88);
        assert_eq!(fl_size, entry_size);
        assert_eq!(pub_off, fl_off + 4 + fl_size + 4);
        assert_eq!(bc_off + bc_len, mtlb.len());
        assert_eq!(bc_len % 16, 0);
        assert_eq!(&mtlb[bc_off..bc_off + 4], &0x0b17_c0deu32.to_le_bytes());
        let priv_off = u64::from_le_bytes(mtlb[56..64].try_into().unwrap()) as usize;
        assert_eq!(&mtlb[pub_off..pub_off + 8], b"\x04\x00\x00\x00ENDT");
        assert_eq!(&mtlb[priv_off..priv_off + 8], b"\x04\x00\x00\x00ENDT");

        // Verify exact tag order matches `xcrun metallib`: NAME, TYPE, HASH, MDSZ, OFFT, VERS, ENDT.
        let mut tags = Vec::new();
        let mut p = fl_off + 8;
        let end = fl_off + 4 + entry_size;
        while p < end {
            let tag = &mtlb[p..p + 4];
            tags.push(std::str::from_utf8(tag).unwrap().to_owned());
            if tag == b"ENDT" {
                break;
            }
            let len = u16::from_le_bytes(mtlb[p + 4..p + 6].try_into().unwrap()) as usize;
            p += 6 + len;
        }
        assert_eq!(tags, vec!["NAME", "TYPE", "HASH", "MDSZ", "OFFT", "VERS", "ENDT"]);

        // Also check a payload where 20 + body_len == 8 (mod 16) (20 + 4 = 24 -> 32).
        let mtlb_odd = build_mtlb(&[0x42, 0x43, 0xc0, 0xde], "main");
        let bc_len_odd = u64::from_le_bytes(mtlb_odd[80..88].try_into().unwrap()) as usize;
        assert_eq!(bc_len_odd, 32);
        assert_eq!(bc_len_odd % 16, 0);

        let hair = wrap_hair("main", [8, 8, 1], &mtlb);
        assert_eq!(&hair[0..4], b"HAIR");
        let elen = u32::from_le_bytes(hair[4..8].try_into().unwrap()) as usize;
        let jlen = u32::from_le_bytes(hair[8..12].try_into().unwrap()) as usize;
        let mlen = u32::from_le_bytes(hair[12..16].try_into().unwrap()) as usize;
        assert_eq!(16 + elen + jlen + mlen, hair.len());
        assert_eq!(&hair[16..16 + elen], b"main");
        assert!(std::str::from_utf8(&hair[16 + elen..16 + elen + jlen])
            .unwrap()
            .contains("\"tg_size\":[8,8,1]"));
        assert_eq!(&hair[16 + elen + jlen..], mtlb.as_slice());
    }
}
