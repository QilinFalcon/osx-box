//! The real game for the tests that need it: the user's own exe and the hand-made answer key.
//!   GRAPHICS_LAYER_GAME_EXE=<exe> GRAPHICS_LAYER_ANSWER_KEY=<layer/sga_abi.h> cargo test --release -- --ignored
//! The description under test is the committed `sga.description`.
#![allow(dead_code)]

pub mod runnable_image;

use graphics_layer::authoring::KnownBuild;
use graphics_layer::authoring::answer_key;
use graphics_layer::description::Description;
use graphics_layer::image::{Image, Layout};

pub struct RealGame {
    pub file_bytes: Vec<u8>,
    pub known: KnownBuild,
    pub description: Description,
}

fn variable(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("set {name} to run this test"))
}

pub fn real_game() -> RealGame {
    let file_bytes = std::fs::read(variable("GRAPHICS_LAYER_GAME_EXE")).expect("the game exe");
    let key_text = graphics_layer::authoring::answer_key::read(&variable("GRAPHICS_LAYER_ANSWER_KEY")).expect("the answer key");
    let description_text = include_str!("../../sga.description");
    RealGame {
        file_bytes,
        known: answer_key::parse(&key_text).expect("answer key"),
        description: Description::parse(description_text).expect("description"),
    }
}

/// The image as a loader lays it out, as far as the file stores it.
pub fn laid_out_as_in_memory(file_bytes: &[u8]) -> Vec<u8> {
    let from_file = Image::parse(file_bytes, Layout::File, None).expect("a PE image");
    let sections = from_file.sections();
    let image_end = sections.iter().map(|section| section.start as usize + section.bytes.len()).max();
    let header_byte_count = sections.iter().map(|section| section.buffer_offset).min().expect("a section");
    let mut memory_bytes = vec![0u8; image_end.expect("a section")];
    memory_bytes[..header_byte_count].copy_from_slice(&file_bytes[..header_byte_count]);
    for section in sections {
        memory_bytes[section.start as usize..section.start as usize + section.bytes.len()].copy_from_slice(section.bytes);
    }
    memory_bytes
}
