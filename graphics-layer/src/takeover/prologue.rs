//! Decides which first instructions of a function can be moved out of the way of a jump.
use super::encode::JUMP_RELATIVE_BYTE_COUNT;
use iced_x86::{Decoder, DecoderOptions, FlowControl, OpKind};

const LONG_MODE_BITNESS: u32 = 64;

#[derive(Debug, PartialEq, Eq)]
pub enum PrologueError {
    /// The function is shorter than the jump that would replace its start.
    FunctionTooShort,
    /// One of the first instructions works relative to its own address, so it cannot run elsewhere.
    PositionDependent {
        offset: usize,
    },
    /// One of the first instructions is a branch, call or return.
    ControlFlow {
        offset: usize,
    },
    /// Code inside the function jumps into the instructions that would be moved.
    BranchIntoMovedCode {
        target_offset: usize,
    },
    Undecodable {
        offset: usize,
    },
}

/// How many bytes of whole instructions at the start of `function` must be moved to make room
/// for a relative jump. `address` is where `function` starts.
pub fn movable_prologue_byte_count(function: &[u8], address: usize) -> Result<usize, PrologueError> {
    if function.len() < JUMP_RELATIVE_BYTE_COUNT {
        return Err(PrologueError::FunctionTooShort);
    }
    let mut decoder = Decoder::with_ip(LONG_MODE_BITNESS, function, address as u64, DecoderOptions::NONE);
    let mut moved_byte_count = 0;
    while moved_byte_count < JUMP_RELATIVE_BYTE_COUNT {
        if !decoder.can_decode() {
            return Err(PrologueError::FunctionTooShort);
        }
        let instruction = decoder.decode();
        if instruction.is_invalid() {
            return Err(PrologueError::Undecodable { offset: moved_byte_count });
        }
        if instruction.flow_control() != FlowControl::Next {
            return Err(PrologueError::ControlFlow { offset: moved_byte_count });
        }
        if instruction.is_ip_rel_memory_operand() {
            return Err(PrologueError::PositionDependent { offset: moved_byte_count });
        }
        moved_byte_count += instruction.len();
    }
    // The rest of the function must not branch back into what was moved (the entry itself is fine).
    while decoder.can_decode() {
        let instruction = decoder.decode();
        let branches_near = matches!(
            instruction.op_kind(0),
            OpKind::NearBranch16 | OpKind::NearBranch32 | OpKind::NearBranch64
        );
        if instruction.is_invalid() || !branches_near {
            continue;
        }
        let target_offset = instruction.near_branch_target().wrapping_sub(address as u64) as usize;
        if target_offset > 0 && target_offset < moved_byte_count {
            return Err(PrologueError::BranchIntoMovedCode { target_offset });
        }
    }
    Ok(moved_byte_count)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ADDRESS: usize = 0x1_4000_1000;

    #[test]
    fn a_stub_that_adjusts_an_argument_and_jumps_on_gives_its_first_instruction() {
        // add rcx, 0x12780 (7 bytes); jmp +0x100
        const STUB: [u8; 12] = [0x48, 0x81, 0xc1, 0x80, 0x27, 0x01, 0x00, 0xe9, 0x00, 0x01, 0x00, 0x00];
        assert_eq!(movable_prologue_byte_count(&STUB, ADDRESS), Ok(7));
    }

    #[test]
    fn whole_instructions_are_moved() {
        // mov [rsp+8], rbx (5 bytes); push rdi; ret
        assert_eq!(
            movable_prologue_byte_count(&[0x48, 0x89, 0x5c, 0x24, 0x08, 0x57, 0xc3], ADDRESS),
            Ok(5)
        );
        // push rbx; sub rsp, 0x20 (4 bytes); xor eax, eax; ret
        assert_eq!(
            movable_prologue_byte_count(&[0x53, 0x48, 0x83, 0xec, 0x20, 0x31, 0xc0, 0xc3], ADDRESS),
            Ok(5)
        );
        // sub rsp, 0x28 (4 bytes); xor eax, eax (2 bytes); ret
        assert_eq!(
            movable_prologue_byte_count(&[0x48, 0x83, 0xec, 0x28, 0x31, 0xc0, 0xc3], ADDRESS),
            Ok(6)
        );
    }

    #[test]
    fn an_instruction_relative_to_itself_is_refused() {
        // mov rax, [rip + 0x100]; ret
        assert_eq!(
            movable_prologue_byte_count(&[0x48, 0x8b, 0x05, 0, 1, 0, 0, 0xc3], ADDRESS),
            Err(PrologueError::PositionDependent { offset: 0 })
        );
    }

    #[test]
    fn a_branch_among_the_first_instructions_is_refused() {
        // xor eax, eax; jmp +0x10
        assert_eq!(
            movable_prologue_byte_count(&[0x31, 0xc0, 0xeb, 0x10, 0x90, 0x90, 0xc3], ADDRESS),
            Err(PrologueError::ControlFlow { offset: 2 })
        );
        // ret; padding
        assert_eq!(
            movable_prologue_byte_count(&[0xc3, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc], ADDRESS),
            Err(PrologueError::ControlFlow { offset: 0 })
        );
    }

    #[test]
    fn a_loop_back_into_the_moved_instructions_is_refused() {
        // push rbx; sub rsp, 0x20; dec ecx; jnz -> offset 1; ret
        let function = [0x53, 0x48, 0x83, 0xec, 0x20, 0xff, 0xc9, 0x75, 0xf8, 0xc3];
        assert_eq!(
            movable_prologue_byte_count(&function, ADDRESS),
            Err(PrologueError::BranchIntoMovedCode { target_offset: 1 })
        );
    }

    #[test]
    fn a_loop_back_to_the_entry_itself_is_fine() {
        // push rbx; sub rsp, 0x20; dec ecx; jnz -> offset 0; ret
        let function = [0x53, 0x48, 0x83, 0xec, 0x20, 0xff, 0xc9, 0x75, 0xf7, 0xc3];
        assert_eq!(movable_prologue_byte_count(&function, ADDRESS), Ok(5));
    }

    #[test]
    fn a_function_shorter_than_the_jump_is_refused() {
        assert_eq!(
            movable_prologue_byte_count(&[0x31, 0xc0, 0xc3], ADDRESS),
            Err(PrologueError::FunctionTooShort)
        );
    }
}
