//! The words of a depth-stencil state's description and the statuses of its making: the
//! native header and the Rust side agree on their count, order and numbers. No GPU.
mod header_values;

use graphics_layer_metal::depth_stencil::{DEPTH_STENCIL_WORD_COUNT, DepthStencilStatus};
use graphics_layer_metal::render_pass::{CompareFunction, DepthStencilDescription, StencilFace, StencilOperation};

const HEADER_TEXT: &str = include_str!("../native/metal4_depth_stencil.h");

fn header_value(name: &str) -> u64 {
    header_values::header_value(HEADER_TEXT, name)
}

#[test]
fn every_word_stands_where_the_header_reads_it() {
    assert_eq!(header_value("GRAPHICS_LAYER_DEPTH_STENCIL_WORD_COUNT"), DEPTH_STENCIL_WORD_COUNT as u64);
    let back = StencilFace {
        when_the_stencil_test_fails: StencilOperation::Zero,
        when_the_depth_test_fails: StencilOperation::Invert,
        when_both_pass: StencilOperation::DecrementWrap,
        compare: CompareFunction::NotEqual,
        read_mask: 0xF0,
        write_mask: u32::MAX,
    };
    let words = DepthStencilDescription {
        depth_compare: CompareFunction::GreaterEqual,
        depth_write: true,
        front: None,
        back: Some(back),
    }
    .words();
    let at = |name: &str| header_value(name) as usize;
    assert_eq!(words[at("GRAPHICS_LAYER_DEPTH_STENCIL_DEPTH_COMPARE")], CompareFunction::GreaterEqual as u64);
    assert_eq!(words[at("GRAPHICS_LAYER_DEPTH_STENCIL_DEPTH_WRITE")], 1);
    let face_word_count = at("GRAPHICS_LAYER_STENCIL_FACE_WORD_COUNT");
    assert_eq!(words[at("GRAPHICS_LAYER_DEPTH_STENCIL_FRONT_FACE")..][..face_word_count], [0; 7]);
    assert_eq!(
        words[at("GRAPHICS_LAYER_DEPTH_STENCIL_BACK_FACE")..][..face_word_count],
        [
            1,
            StencilOperation::Zero as u64,
            StencilOperation::Invert as u64,
            StencilOperation::DecrementWrap as u64,
            CompareFunction::NotEqual as u64,
            0xF0,
            u64::from(u32::MAX)
        ]
    );
}

#[test]
fn the_statuses_have_the_headers_numbers() {
    for (name, status) in [
        ("SeamsDepthStencilWordsDescribeNone", DepthStencilStatus::WordsDescribeNone),
        ("SeamsDepthStencilRefusedByTheDevice", DepthStencilStatus::RefusedByTheDevice),
    ] {
        assert_eq!(DepthStencilStatus::of_word(header_value(name)), status, "{name}");
    }
    assert_eq!(header_value("SeamsDepthStencilMade"), 0);
}
