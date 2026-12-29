//! How many bytes a function has, when that is certain.
//!
//! The unwinder's table lists every function that has a frame. A function without a frame is
//! not listed (a stub that adjusts an argument and jumps on, a leaf). Its end is certain when
//! its code runs straight, without a branch, into a return or a jump away; or, with branches,
//! when every one of them stays inside and the code after each return or jump before the end
//! is where a branch seen before it goes (so nothing is read as code that no path reaches).
use super::{LONG_MODE_BITNESS, UNLISTED_FUNCTION_INSTRUCTION_LIMIT, ends_unlisted_function};
use crate::image::{Image, Rva};
use iced_x86::{Decoder, DecoderOptions, FlowControl, OpKind};
use std::collections::BTreeSet;
use std::ops::Range;

/// The bytes of the function at `entry`: its unwind chunk, or for an unlisted function the
/// run of code up to and with its last return or jump away. Nothing when neither is certain.
pub fn certain_extent_of_function(image: &Image<'_>, entry: Rva) -> Option<Range<Rva>> {
    if !image.is_code(entry) {
        return None;
    }
    image
        .function_chunk_starting_at(entry)
        .or_else(|| run_ending_at_its_last_leave(image, entry))
}

fn run_ending_at_its_last_leave(image: &Image<'_>, entry: Rva) -> Option<Range<Rva>> {
    let byte_limit = image
        .next_function_chunk_start(entry)
        .map_or(usize::MAX, |next| (next - entry) as usize);
    let bytes = image.read_up_to(entry, byte_limit)?;
    let (start, limit) = (u64::from(entry), u64::from(entry) + bytes.len() as u64);
    let mut decoder = Decoder::with_ip(LONG_MODE_BITNESS, bytes, start, DecoderOptions::NONE);
    // Where the branches read so far go, inside the function.
    let mut branched_to = BTreeSet::new();
    for _ in 0..UNLISTED_FUNCTION_INSTRUCTION_LIMIT {
        if !decoder.can_decode() {
            return None;
        }
        let instruction = decoder.decode();
        if instruction.is_invalid() {
            return None;
        }
        let goes_to = matches!(
            instruction.op_kind(0),
            OpKind::NearBranch16 | OpKind::NearBranch32 | OpKind::NearBranch64
        )
        .then(|| instruction.near_branch_target());
        let stays_inside = goes_to.filter(|target| (start..limit).contains(target));
        match instruction.flow_control() {
            FlowControl::Next | FlowControl::Call | FlowControl::IndirectCall => continue,
            // A conditional branch out of the function is no shape read here.
            FlowControl::ConditionalBranch => _ = branched_to.insert(stays_inside?),
            // A jump backwards or forwards inside ends a path as a return does.
            FlowControl::UnconditionalBranch => branched_to.extend(stays_inside),
            _ if ends_unlisted_function(&instruction) => {}
            _ => return None,
        }
        if !matches!(instruction.flow_control(), FlowControl::ConditionalBranch) {
            let next = instruction.next_ip();
            match branched_to.range(next..).next() {
                // The last leave: no branch goes behind it.
                None => return Some(entry..next as Rva),
                // Code follows that a branch reaches.
                Some(nearest) if *nearest == next => {}
                // Bytes follow that nothing seen so far reaches.
                Some(_) => return None,
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::Layout;
    use crate::image::test_image::TestImageBuilder;

    /// `add rcx, 0x12780; jmp +0x100`, then padding.
    const STUB: [u8; 16] = [
        0x48, 0x81, 0xc1, 0x80, 0x27, 0x01, 0x00, 0xe9, 0x00, 0x01, 0x00, 0x00, 0xcc, 0xcc, 0xcc, 0xcc,
    ];
    const STUB_BYTE_COUNT: u32 = 12;
    /// `test ecx, ecx; je +1; nop; ret`
    const WITH_A_BRANCH_INSIDE: [u8; 6] = [0x85, 0xc9, 0x74, 0x01, 0x90, 0xc3];

    fn extent_in(code: &[u8], listed_chunk: Option<(u32, u32)>, entry_in_code: u32) -> Option<Range<u32>> {
        let mut builder = TestImageBuilder::new().code(code);
        if let Some((start, end)) = listed_chunk {
            builder = builder.function_chunk(start, end);
        }
        let built = builder.build();
        let image = Image::parse(&built.file_bytes, Layout::File, None).unwrap();
        certain_extent_of_function(&image, built.code_start + entry_in_code)
            .map(|extent| extent.start - built.code_start..extent.end - built.code_start)
    }

    #[test]
    fn a_listed_function_has_the_extent_of_its_chunk() {
        assert_eq!(extent_in(&WITH_A_BRANCH_INSIDE, Some((0, 6)), 0), Some(0..6));
    }

    #[test]
    fn an_unlisted_stub_ends_with_its_jump_away() {
        assert_eq!(extent_in(&STUB, None, 0), Some(0..STUB_BYTE_COUNT));
    }

    #[test]
    fn an_unlisted_function_whose_branches_stay_inside_ends_with_its_last_leave() {
        assert_eq!(extent_in(&WITH_A_BRANCH_INSIDE, None, 0), Some(0..6));
        // `test ecx, ecx; jne +1; ret; nop; jmp rax`, then padding: the return in the middle
        // is followed by where the branch goes.
        const A_RETURN_IN_THE_MIDDLE: [u8; 12] = [0x85, 0xc9, 0x75, 0x01, 0xc3, 0x90, 0xff, 0xe0, 0xcc, 0xcc, 0xcc, 0xcc];
        assert_eq!(extent_in(&A_RETURN_IN_THE_MIDDLE, None, 0), Some(0..8));
    }

    #[test]
    fn bytes_behind_a_return_that_no_branch_reaches_make_the_extent_uncertain() {
        // `test ecx, ecx; jne +2; ret; nop; nop; ret`: the branch goes one byte behind the
        // byte that follows the return.
        const A_GAP_BEHIND_THE_RETURN: [u8; 8] = [0x85, 0xc9, 0x75, 0x02, 0xc3, 0x90, 0x90, 0xc3];
        assert_eq!(extent_in(&A_GAP_BEHIND_THE_RETURN, None, 0), None);
    }

    #[test]
    fn a_conditional_branch_out_of_the_function_makes_the_extent_uncertain() {
        // `test ecx, ecx; je -0x40; ret`
        const BRANCHES_OUT: [u8; 5] = [0x85, 0xc9, 0x74, 0xc0, 0xc3];
        assert_eq!(extent_in(&BRANCHES_OUT, None, 0), None);
    }

    #[test]
    fn code_that_runs_into_the_next_listed_function_has_no_certain_extent() {
        const NOPS_THEN_A_LISTED_RETURN: [u8; 5] = [0x90, 0x90, 0x90, 0x90, 0xc3];
        assert_eq!(extent_in(&NOPS_THEN_A_LISTED_RETURN, Some((4, 5)), 0), None);
    }

    #[test]
    fn a_place_that_is_not_code_has_no_extent() {
        let built = TestImageBuilder::new().code(&STUB).read_only_data(&[0xc3; 8]).build();
        let image = Image::parse(&built.file_bytes, Layout::File, None).unwrap();
        assert_eq!(certain_extent_of_function(&image, built.read_only_data_start), None);
    }
}
