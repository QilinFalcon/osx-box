//! The few x86-64 instructions a gate is made of.

pub(super) const COUNT_CALL_BYTE_COUNT: usize = 8;
pub(super) const NOTE_RETURN_ADDRESS_BYTE_COUNT: usize = 13;
pub(super) const JUMP_THROUGH_CELL_BYTE_COUNT: usize = 6;
pub(super) const JUMP_TO_ABSOLUTE_BYTE_COUNT: usize = 14;
pub(super) const JUMP_RELATIVE_BYTE_COUNT: usize = 5;

#[derive(Debug, PartialEq, Eq)]
pub struct OutOfReach;

fn relative_32(from_end_of_instruction: usize, to: usize) -> Result<[u8; 4], OutOfReach> {
    let distance = (to as i64).wrapping_sub(from_end_of_instruction as i64);
    i32::try_from(distance).map(i32::to_le_bytes).map_err(|_| OutOfReach)
}

/// `lock inc qword ptr [cell]`, placed at `at`.
pub(super) fn count_call(at: usize, cell: usize) -> Result<[u8; COUNT_CALL_BYTE_COUNT], OutOfReach> {
    let relative = relative_32(at + COUNT_CALL_BYTE_COUNT, cell)?;
    Ok([0xf0, 0x48, 0xff, 0x05, relative[0], relative[1], relative[2], relative[3]])
}

/// `mov rax, [rsp]` and `mov gs:[displacement], rax`: at the entry of a function the top of the
/// stack is where it returns to, and `rax` carries no argument.
pub(super) fn note_return_address(gs_displacement: u32) -> [u8; NOTE_RETURN_ADDRESS_BYTE_COUNT] {
    let displacement = gs_displacement.to_le_bytes();
    [
        0x48,
        0x8b,
        0x04,
        0x24,
        0x65,
        0x48,
        0x89,
        0x04,
        0x25,
        displacement[0],
        displacement[1],
        displacement[2],
        displacement[3],
    ]
}

/// `jmp qword ptr [cell]`, placed at `at`.
pub(super) fn jump_through_cell(at: usize, cell: usize) -> Result<[u8; JUMP_THROUGH_CELL_BYTE_COUNT], OutOfReach> {
    let relative = relative_32(at + JUMP_THROUGH_CELL_BYTE_COUNT, cell)?;
    Ok([0xff, 0x25, relative[0], relative[1], relative[2], relative[3]])
}

/// `jmp qword ptr [next 8 bytes]` followed by the target: reaches any address.
pub(super) fn jump_to_absolute(target: usize) -> [u8; JUMP_TO_ABSOLUTE_BYTE_COUNT] {
    let mut code = [0u8; JUMP_TO_ABSOLUTE_BYTE_COUNT];
    code[..6].copy_from_slice(&[0xff, 0x25, 0, 0, 0, 0]);
    code[6..].copy_from_slice(&(target as u64).to_le_bytes());
    code
}

/// `jmp target`, placed at `at`.
pub(super) fn jump_relative(at: usize, target: usize) -> Result<[u8; JUMP_RELATIVE_BYTE_COUNT], OutOfReach> {
    let relative = relative_32(at + JUMP_RELATIVE_BYTE_COUNT, target)?;
    Ok([0xe9, relative[0], relative[1], relative[2], relative[3]])
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced_x86::{Decoder, DecoderOptions, Mnemonic};

    fn decode(code: &[u8], at: usize) -> iced_x86::Instruction {
        Decoder::with_ip(64, code, at as u64, DecoderOptions::NONE).decode()
    }

    #[test]
    fn the_count_addresses_its_cell() {
        let (at, cell) = (0x7000_1000, 0x7000_8010);
        let instruction = decode(&count_call(at, cell).unwrap(), at);
        assert_eq!(instruction.mnemonic(), Mnemonic::Inc);
        assert!(instruction.has_lock_prefix());
        assert_eq!(instruction.ip_rel_memory_address(), cell as u64);
    }

    #[test]
    fn the_note_reads_the_top_of_the_stack_and_writes_the_threads_word() {
        use iced_x86::{OpKind, Register};
        let code = note_return_address(0x1490);
        let mut decoder = Decoder::with_ip(64, &code, 0x4000, DecoderOptions::NONE);
        let read = decoder.decode();
        assert_eq!(
            (read.mnemonic(), read.op0_register(), read.memory_base()),
            (Mnemonic::Mov, Register::RAX, Register::RSP)
        );
        assert_eq!(read.memory_displacement64(), 0);
        let write = decoder.decode();
        assert_eq!(
            (write.mnemonic(), write.op0_kind(), write.op1_register()),
            (Mnemonic::Mov, OpKind::Memory, Register::RAX)
        );
        assert_eq!(
            (write.segment_prefix(), write.memory_base(), write.memory_displacement64()),
            (Register::GS, Register::None, 0x1490)
        );
        assert_eq!(decoder.position(), code.len());
    }

    #[test]
    fn the_jump_through_a_cell_addresses_its_cell() {
        let (at, cell) = (0x7000_1008, 0x7000_0ff0);
        let instruction = decode(&jump_through_cell(at, cell).unwrap(), at);
        assert_eq!(instruction.mnemonic(), Mnemonic::Jmp);
        assert_eq!(instruction.ip_rel_memory_address(), cell as u64);
    }

    #[test]
    fn the_absolute_jump_reads_the_word_behind_it() {
        let code = jump_to_absolute(0x1234_5678_9abc);
        let instruction = decode(&code, 0x4000);
        assert_eq!(instruction.ip_rel_memory_address(), 0x4006);
        assert_eq!(u64::from_le_bytes(code[6..].try_into().unwrap()), 0x1234_5678_9abc);
    }

    #[test]
    fn the_relative_jump_reaches_forwards_and_backwards() {
        for target in [0x7000_0000usize, 0x9000_0000] {
            let at = 0x8000_0000;
            assert_eq!(decode(&jump_relative(at, target).unwrap(), at).near_branch_target(), target as u64);
        }
    }

    #[test]
    fn a_target_further_than_a_32_bit_distance_is_refused() {
        assert_eq!(jump_relative(0x1000, 0x2_0000_0000), Err(OutOfReach));
        assert_eq!(count_call(0x2_0000_0000, 0x1000), Err(OutOfReach));
    }
}
