//! The argument layout rule was first written in `prototypes/first-layer/mtl4_compute.m` (`l4_layout`), where it
//! was compared with the shader converter's own reflection of real translated programs. Ours
//! must give the same offsets. The first version stays where it is and is built into the test
//! library by `build.rs`; no GPU work is done here.
#![cfg(all(feature = "gpu-tests", target_os = "macos"))]

use graphics_layer_metal::arguments::{Argument, ArgumentLayout};

const COMPARED_LAYOUT_COUNT: usize = 20_000;
const MOST_ARGUMENTS: u64 = 16;
const MOST_CONSTANT_WORDS: u64 = 9;
const FIRST_VERSION_CONSTANTS: u32 = 0;
const FIRST_VERSION_ADDRESS: u32 = 1;
const FIRST_VERSION_SAMPLERS: u32 = 2;

#[repr(C)]
struct FirstVersionArgument {
    kind: u32,
    word_count: u32,
}

unsafe extern "C" {
    fn l4_layout(arguments: *const FirstVersionArgument, argument_count: u32, offsets: *mut u32) -> u32;
}

/// A small generator of test values, the same on every run.
struct TestValues(u64);

impl TestValues {
    fn below(&mut self, limit: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) % limit
    }
}

fn random_arguments(values: &mut TestValues) -> Vec<Argument> {
    let count = values.below(MOST_ARGUMENTS + 1) as usize;
    let mut arguments: Vec<Argument> = (0..count)
        .map(|_| match values.below(2) {
            0 => Argument::Constants {
                word_count: values.below(MOST_CONSTANT_WORDS) as u32,
            },
            _ => Argument::Address,
        })
        .collect();
    if count > 0 && values.below(2) == 0 {
        arguments[count - 1] = Argument::StaticSamplers;
    }
    arguments
}

fn as_first_version(argument: &Argument) -> FirstVersionArgument {
    match argument {
        Argument::Constants { word_count } => FirstVersionArgument {
            kind: FIRST_VERSION_CONSTANTS,
            word_count: *word_count,
        },
        Argument::Address => FirstVersionArgument {
            kind: FIRST_VERSION_ADDRESS,
            word_count: 0,
        },
        Argument::StaticSamplers => FirstVersionArgument {
            kind: FIRST_VERSION_SAMPLERS,
            word_count: 0,
        },
    }
}

#[test]
fn random_argument_lists_are_laid_out_as_in_the_first_version() {
    let mut values = TestValues(0xA26);
    for _ in 0..COMPARED_LAYOUT_COUNT {
        let arguments = random_arguments(&mut values);
        let ours = ArgumentLayout::of(&arguments).unwrap();
        let first_version_arguments: Vec<FirstVersionArgument> = arguments.iter().map(as_first_version).collect();
        let mut first_version_offsets = vec![0u32; arguments.len()];
        // SAFETY: both arrays hold as many elements as the count says.
        let first_version_byte_count = unsafe {
            l4_layout(
                first_version_arguments.as_ptr(),
                arguments.len() as u32,
                first_version_offsets.as_mut_ptr(),
            )
        };
        let our_offsets: Vec<u32> = ours.byte_offsets().iter().map(|offset| *offset as u32).collect();
        assert_eq!(our_offsets, first_version_offsets, "{arguments:?}");
        assert_eq!(ours.byte_count() as u32, first_version_byte_count, "{arguments:?}");
    }
}
