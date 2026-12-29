//! Turns one decoded instruction into its part of a shape.
use super::hash::ShapeHasher;
use super::{ShapedInstruction, reads_thread_storage};
use crate::image::{Image, Rva};
use iced_x86::{FlowControl, Instruction, Mnemonic, OpKind, Register};

/// Immediates below this are taken as enum values and kept; larger ones are taken as offsets,
/// sizes or addresses and left out.
const ENUM_LIKE_IMMEDIATE_LIMIT: u64 = 0x100;

/// Marks in the token stream. They only have to differ from each other.
const MARK_REGISTER: u64 = 1;
const MARK_MEMORY: u64 = 2;
const MARK_KEPT_IMMEDIATE: u64 = 3;
const MARK_DROPPED_IMMEDIATE: u64 = 4;
const MARK_BRANCH_TARGET: u64 = 5;
const MARK_KEPT_DISPLACEMENT: u64 = 6;
const MARK_THREAD_STORAGE_READ: u64 = 7;

/// The loader this layer runs under rewrites every thread storage read into a call of its own
/// helper followed by this filler, to keep the length. Both forms must give the same token.
const THREAD_STORAGE_REWRITE_FILLER_BYTE_COUNT: usize = 4;

fn is_thread_storage_rewrite(instruction: &Instruction, follower: Option<&Instruction>) -> bool {
    let filler_follows =
        follower.is_some_and(|next| next.mnemonic() == Mnemonic::Nop && next.len() == THREAD_STORAGE_REWRITE_FILLER_BYTE_COUNT);
    instruction.mnemonic() == Mnemonic::Call && instruction.op_kind(0) == OpKind::NearBranch64 && filler_follows
}

fn immediate_of(instruction: &Instruction) -> Option<i64> {
    (0..instruction.op_count()).find_map(|operand| match instruction.op_kind(operand) {
        OpKind::Immediate8 | OpKind::Immediate16 | OpKind::Immediate32 | OpKind::Immediate64 => Some(instruction.immediate(operand) as i64),
        OpKind::Immediate8to16 | OpKind::Immediate8to32 | OpKind::Immediate8to64 | OpKind::Immediate32to64 => {
            Some(instruction.immediate(operand) as i64)
        }
        _ => None,
    })
}

fn has_memory_operand(instruction: &Instruction) -> bool {
    (0..instruction.op_count()).any(|operand| instruction.op_kind(operand) == OpKind::Memory)
}

fn is_indirect_transfer(instruction: &Instruction) -> bool {
    matches!(instruction.flow_control(), FlowControl::IndirectCall | FlowControl::IndirectBranch)
}

fn rva_in_image(image: &Image<'_>, address: u64) -> Option<Rva> {
    Rva::try_from(address).ok().filter(|rva| image.declares(*rva))
}

fn token_of(instruction: &Instruction, shaped: &ShapedInstruction) -> u64 {
    let mut hasher = ShapeHasher::new();
    hasher.write_u64(instruction.mnemonic() as u64);
    for operand in 0..instruction.op_count() {
        match instruction.op_kind(operand) {
            OpKind::Register => {
                hasher.write_u64(MARK_REGISTER);
                hasher.write_u64(instruction.op_register(operand) as u64);
            }
            OpKind::Memory => {
                hasher.write_u64(MARK_MEMORY);
                hasher.write_u64(instruction.memory_base() as u64);
                hasher.write_u64(instruction.memory_index() as u64);
                hasher.write_u64(u64::from(instruction.memory_index_scale()));
                hasher.write_u64(instruction.segment_prefix() as u64);
                if let Some(displacement) = shaped.memory_displacement.filter(|_| is_indirect_transfer(instruction)) {
                    hasher.write_u64(MARK_KEPT_DISPLACEMENT);
                    hasher.write_u64(displacement as u64);
                }
            }
            OpKind::NearBranch16 | OpKind::NearBranch32 | OpKind::NearBranch64 => hasher.write_u64(MARK_BRANCH_TARGET),
            _ => match shaped.immediate.filter(|value| value.unsigned_abs() < ENUM_LIKE_IMMEDIATE_LIMIT) {
                Some(value) => {
                    hasher.write_u64(MARK_KEPT_IMMEDIATE);
                    hasher.write_u64(value as u64);
                }
                None => hasher.write_u64(MARK_DROPPED_IMMEDIATE),
            },
        }
    }
    hasher.finish().0
}

fn thread_storage_read(rva: Rva, byte_count: usize) -> ShapedInstruction {
    let mut hasher = ShapeHasher::new();
    hasher.write_u64(MARK_THREAD_STORAGE_READ);
    ShapedInstruction {
        rva,
        byte_count: byte_count as u8,
        token: hasher.finish().0,
        memory_displacement: None,
        immediate: None,
        index_multiple: None,
        direct_target: None,
        referenced_data: None,
    }
}

/// Shapes `instruction`. `follower` is the instruction after it; the result says whether the
/// follower was taken into the same shaped instruction.
pub(super) fn shape_instruction(image: &Image<'_>, instruction: &Instruction, follower: Option<&Instruction>) -> (ShapedInstruction, bool) {
    let rva = instruction.ip() as Rva;
    if reads_thread_storage(instruction) {
        return (thread_storage_read(rva, instruction.len()), false);
    }
    if is_thread_storage_rewrite(instruction, follower) {
        return (
            thread_storage_read(rva, instruction.len() + THREAD_STORAGE_REWRITE_FILLER_BYTE_COUNT),
            true,
        );
    }
    let is_direct_transfer =
        matches!(instruction.op_kind(0), OpKind::NearBranch64) && matches!(instruction.mnemonic(), Mnemonic::Call | Mnemonic::Jmp);
    let memory = has_memory_operand(instruction);
    let relative_to_instruction = memory && instruction.is_ip_rel_memory_operand();
    let absolute_memory = memory && instruction.memory_base() == Register::None && instruction.memory_index() == Register::None;
    let mut shaped = ShapedInstruction {
        rva,
        byte_count: instruction.len() as u8,
        token: 0,
        memory_displacement: (memory && !relative_to_instruction && !absolute_memory).then(|| instruction.memory_displacement64() as i64),
        immediate: immediate_of(instruction),
        index_multiple: (memory && instruction.memory_index() != Register::None)
            .then(|| i64::from(instruction.memory_index_scale()) + i64::from(instruction.memory_base() == instruction.memory_index())),
        direct_target: is_direct_transfer
            .then(|| rva_in_image(image, instruction.near_branch_target()))
            .flatten(),
        referenced_data: relative_to_instruction
            .then(|| rva_in_image(image, instruction.ip_rel_memory_address()))
            .flatten(),
    };
    shaped.token = token_of(instruction, &shaped);
    (shaped, false)
}
