#![allow(unused_imports)]
//! What the layer's native library makes by handle, through its one door: a buffer over
//! pages that are somebody's already, a texture buffer over it, the textures of nothing and a
//! sampler. Small bounded work only: one copy of two pages.
#![cfg(all(feature = "gpu-tests", target_os = "macos"))]

use seams_metal4::library_memory::{NoBufferOverPages, NoTextureBuffer, TILE_BYTE_COUNT, TexelsOfABuffer, TilesMapped};
use seams_metal4::list::{BufferBytes, Command, ListRecorder};
use seams_metal4::native_library::{Committed, NativeLibrary, Work};
use seams_metal4::pixel_format::ColourPixelFormat;
use seams_metal4::sampler::SamplerDescription;
use seams_metal4::samplers_of_the_layer::SamplerMaker;
use seams_metal4::view_heap::{KindOfNumbers, TextureShape, ViewHeapMaker};
use seams_metal4::streamed_texture::StreamedTextureDescription;
use seams_metal4::streamed_textures_of_the_layer::{StreamedTextureMaker, TilesOfALevel};
use std::collections::HashSet;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(2);


/// kind 0: unmap, map. 1: unmap, commit, map. 2: map over the old page, no unmap. 3: unmap, wait until idle, map.
fn lost(kind: u32, busy: bool) -> (usize, usize) {
    const R: u64 = 1024; const S: u64 = 256; const N: u64 = 64; const ROUNDS: u64 = 150;
    let library = NativeLibrary::linked();
    let section = library.section(S * TILE_BYTE_COUNT).unwrap();
    for t in 0..S { unsafe { section.bytes.as_ptr().add((t * TILE_BYTE_COUNT) as usize).cast::<u32>().write(t as u32 + 1) }; }
    let range = library.range_of_addresses(R * TILE_BYTE_COUNT).unwrap();
    let back = library.make_shared_buffer(4 * R).unwrap();
    let big = library.make_shared_buffer(64 << 20).unwrap();
    unsafe { library.make_resident(section.handle.0) };
    let commit = |copies: Vec<(BufferBytes, BufferBytes, u64)>| {
        let mut list = ListRecorder::new();
        for (source, target, byte_count) in copies { list.record(Command::CopyBuffer { source, target, byte_count }); }
        unsafe { library.commit(&[Work::Compute(list.finish())]) }.unwrap().commit
    };
    let at = |buffer, first_byte| BufferBytes { buffer, first_byte };
    let load = || commit((0..4).map(|_| (at(big.handle, 0), at(big.handle, 32 << 20), 32 << 20)).collect());
    let mut now = vec![0_u32; R as usize];
    let (mut wrong, mut rounds) = (0, 0);
    for round in 0..ROUNDS {
        let places: Vec<u64> = (0..N).map(|i| (round * 37 + i * 5) % R).collect();
        let maps: Vec<_> = places.iter().enumerate().map(|(i, p)| { let q = (round * 13 + i as u64 * 7) % S; now[*p as usize] = q as u32 + 1;
            TilesMapped { first_tile: *p, tile_count: 1, first_tile_in_the_section: q } }).collect();
        let none: Vec<_> = maps.iter().map(|m| TilesMapped { first_tile_in_the_section: 0, ..*m }).collect();
        if busy { load(); load(); }
        if kind != 2 { assert!(unsafe { library.map_tiles(range.buffer, None, &none) }); }
        if kind == 1 { load(); }
        if kind == 3 { let c = load(); assert!(library.wait(c, TIMEOUT)); }
        assert!(unsafe { library.map_tiles(range.buffer, Some(section.handle), &maps) });
        let c = commit((0..R).map(|t| (at(range.buffer, t * TILE_BYTE_COUNT), at(back.handle, 4 * t), 4)).collect());
        assert!(library.wait(c, TIMEOUT), "the GPU is late in round {round}");
        assert_eq!(library.progress().error, None);
        let read = unsafe { std::slice::from_raw_parts(back.bytes.as_ptr().cast::<u32>(), R as usize) };
        let bad = read.iter().zip(&now).filter(|(a, b)| a != b).count();
        wrong += bad; rounds += (bad != 0) as usize;
        if bad != 0 { // heal, so that a round counts its own
            let all: Vec<_> = now.iter().enumerate().filter(|(_, n)| **n != 0).map(|(p, n)| TilesMapped { first_tile: p as u64, tile_count: 1, first_tile_in_the_section: *n as u64 - 1 }).collect();
            assert!(unsafe { library.map_tiles(range.buffer, Some(section.handle), &all) });
            library.wait(load(), TIMEOUT);
        }
    }
    (wrong, rounds)
}
#[test]
fn order() {
    let begun = std::time::Instant::now();
    for (kind, name) in [(0, "unmap,map"), (1, "unmap,commit,map"), (2, "map over"), (3, "unmap,idle,map")] {
        for busy in [false, true] { println!("{name:18} busy {busy}: (tiles, rounds of 150) wrong {:?} at {:?}", lost(kind, busy), begun.elapsed()); }
    }
}
