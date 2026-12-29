//! Which reads of memory and textures may be made at another place than the program says.

use std::collections::HashSet;

use super::bitcode::{AirModule, CastOp, Op, V};
use super::opt::AirDom;

fn called(air: &AirModule, id: u32) -> Option<(&str, u64, &[V])> {
    let Op::Call { func, args } = &air.inst(id).op else { return None };
    let called = &air.funcs()[*func as usize];
    Some((called.name.as_str(), called.param_attr, args))
}

/// Whether the texture is read at a level the program names. One that takes its level from the
/// pixels beside it needs those to read as well.
fn reads_a_named_level(air: &AirModule, id: u32) -> bool {
    let Some((name, _, args)) = called(air, id) else { return false };
    if name.starts_with("air.read_texture_") || name.starts_with("air.gather_texture_") {
        return true;
    }
    if !name.starts_with("air.sample_texture_") && !name.starts_with("air.sample_compare_") {
        return false;
    }
    // .., whether the level is named, the level, the least level, the kind of access.
    name.contains("_grad.") || args.len().checked_sub(4).is_some_and(|at| air.const_int(args[at]).is_some_and(|named| named != 0))
}

/// Whether what others read may be another after it, or other threads are waited for.
pub(super) fn may_change_memory(air: &AirModule, id: u32) -> bool {
    match &air.inst(id).op {
        Op::Store { ptr, .. } => !matches!(air.ptr_space(*ptr), Some(0 | 3)),
        Op::AtomicRmw { .. } | Op::CmpXchg { .. } => true,
        Op::Call { .. } => called(air, id).is_none_or(|(name, attributes, _)| {
            let reads_a_texture = ["air.read_texture_", "air.gather_texture_", "air.sample_texture_", "air.sample_compare_"];
            let asks_the_other_lanes = name.starts_with("air.simd_") && !name.contains("barrier");
            !matches!(attributes, 3 | 4) && !asks_the_other_lanes && !reads_a_texture.iter().any(|kind| name.starts_with(kind))
        }),
        _ => false,
    }
}

fn is_of_a_buffer(air: &AirModule, id: u32) -> Option<V> {
    match air.inst(id).op {
        Op::Load { ptr, volatile: false, .. } if air.ptr_space(ptr) == Some(1) => Some(ptr),
        _ => None,
    }
}

/// A read of a buffer that gives nothing where it lies outside: it can be made though the program
/// might not have come to it.
pub(super) fn is_checked(air: &AirModule, id: u32) -> bool {
    let Some(mut at) = is_of_a_buffer(air, id) else { return false };
    while let V::Inst(id) = at {
        at = match &air.inst(id).op {
            Op::Cast { op: CastOp::Bitcast, v } => *v,
            Op::Gep { ptr, indices, .. } if indices.iter().all(|index| air.const_int(*index).is_some()) => *ptr,
            Op::Select { f: V::Inst(outside), .. } => {
                return matches!(air.inst(*outside).op, Op::Cast { op: CastOp::IntToPtr, v } if air.const_int(v) == Some(0));
            }
            _ => return false,
        };
    }
    false
}

/// A read that gives the same later on, as long as nothing is written in between.
pub(super) fn can_wait(air: &AirModule, id: u32) -> bool {
    is_of_a_buffer(air, id).is_some() || reads_a_named_level(air, id)
}

/// Whether a read in the block `from` is better made at the start of the block `to`, which `from`
/// dominates: some way leads past `to`, nothing is written on those that lead there, and `to` does
/// not run again without `from`.
pub(super) fn is_better_made_in(air: &AirModule, dom: &AirDom, read: u32, from: usize, to: usize) -> bool {
    let (mut leads_past, mut seen, mut ahead) = (false, HashSet::from([from, to]), vec![from]);
    while let Some(block) = ahead.pop() {
        let next = dom.after(air, block);
        leads_past |= next.is_empty() || next.contains(&from);
        ahead.extend(next.into_iter().filter(|block| seen.insert(*block)));
    }
    // Behind a loop of its own it would be made in every turn.
    let (mut turns, mut seen, mut ahead) = (false, HashSet::from([from]), dom.after(air, to));
    while let Some(block) = ahead.pop() {
        turns |= block == to;
        if seen.insert(block) {
            ahead.extend(dom.after(air, block));
        }
    }
    if !leads_past || turns {
        return false;
    }
    let (mut between, mut behind) = (HashSet::from([from, to]), dom.before(to).to_vec());
    while let Some(block) = behind.pop() {
        if between.insert(block) {
            behind.extend(dom.before(block));
        }
    }
    between.remove(&to);
    between.into_iter().all(|block| {
        let body = &air.blocks[block].body;
        let first = if block == from { body.iter().position(|id| *id == read).unwrap_or(0) } else { 0 };
        body[first..].iter().all(|id| !may_change_memory(air, *id))
    })
}

#[cfg(test)]
mod tests {
    use super::super::bitcode::{BinOp, Term, Ty};
    use super::super::opt::optimise;
    use super::*;

    /// A program with a buffer, its length, a place to write to, and a number only the run knows.
    struct Program {
        air: AirModule,
        word: Ty,
        word_p1: Ty,
    }

    const RESULT: V = V::Arg(2);
    const NUMBER: V = V::Arg(3);

    impl Program {
        fn new(blocks: usize) -> Self {
            let mut air = AirModule::new();
            let (byte, long, word) = (air.i8(), air.i64(), air.i32());
            let (i8_p1, word_p1) = (air.ptr(byte, 1), air.ptr(word, 1));
            air.define_entry("main", vec![i8_p1, long, word_p1, word]);
            for _ in 0..blocks {
                air.add_block();
            }
            Self { air, word, word_p1 }
        }

        /// A checked read, as the lowering writes one.
        fn read(&mut self, block: usize, offset: i64) -> V {
            let (byte, truth) = (self.air.i8(), self.air.i1());
            let i8_p1 = self.air.ptr(byte, 1);
            let (offset, nowhere) = (self.air.c_i64(offset), self.air.c_i64(0));
            let at = self.air.emit(block, i8_p1, Op::Gep { inbounds: false, pointee: byte, ptr: V::Arg(0), indices: vec![offset] });
            let cond = self.air.emit(block, truth, Op::Cmp { pred: 36, a: offset, b: V::Arg(1) });
            let outside = self.air.emit(block, i8_p1, Op::Cast { op: CastOp::IntToPtr, v: nowhere });
            let chosen = self.air.emit(block, i8_p1, Op::Select { cond, t: at, f: outside });
            let ptr = self.air.emit(block, self.word_p1, Op::Cast { op: CastOp::Bitcast, v: chosen });
            self.air.emit(block, self.word, Op::Load { ptr, align_log2: 2, volatile: false })
        }

        fn write(&mut self, block: usize, val: V) {
            let void = self.air.void();
            self.air.emit(block, void, Op::Store { ptr: RESULT, val, align_log2: 2, volatile: false });
        }

        fn is(&mut self, block: usize, value: V) -> V {
            let truth = self.air.i1();
            self.air.emit(block, truth, Op::Cmp { pred: 32, a: NUMBER, b: value })
        }

        fn ends(&mut self, terms: &[Term]) {
            for (block, term) in terms.iter().enumerate() {
                self.air.terminate(block, *term);
            }
        }

        fn block_of(&self, value: V) -> Option<usize> {
            self.air.blocks.iter().position(|block| block.body.iter().any(|id| V::Inst(*id) == value))
        }
    }

    /// A loop that adds up what it reads; returns where the read is made in the end.
    fn read_in_a_loop(change: impl FnOnce(&mut Program, V), only_in_some_turns: bool) -> Option<usize> {
        let [before, top, sometimes, bottom, after] = [0, 1, 2, 3, 4];
        let mut program = Program::new(5);
        let zero = program.air.c_i32(0);
        let turn = program.air.emit(top, program.word, Op::Phi(Vec::new()));
        let read = program.read(if only_in_some_turns { sometimes } else { top }, 8);
        change(&mut program, turn);
        if only_in_some_turns {
            // Something of its own, so that the block is not left out.
            let double = program.air.emit(sometimes, program.word, Op::Bin { op: BinOp::Add, a: read, b: read, fast_math: 0 });
            let private = program.air.ptr(program.word, 0);
            let (one, void) = (program.air.c_i32(1), program.air.void());
            let slot = program.air.emit(before, private, Op::Alloca { value_ty: program.word, size_ty: program.word, size: one, align_log2: 2 });
            program.air.emit(sometimes, void, Op::Store { ptr: slot, val: double, align_log2: 2, volatile: false });
        }
        let (one, stop) = (program.air.c_i32(1), if only_in_some_turns { NUMBER } else { read });
        let next = program.air.emit(bottom, program.word, Op::Bin { op: BinOp::Add, a: turn, b: one, fast_math: 0 });
        let sum = program.air.emit(bottom, program.word, Op::Bin { op: BinOp::Xor, a: next, b: stop, fast_math: 0 });
        program.air.set_phi_incoming(turn, vec![(zero, before), (sum, bottom)]);
        let (some, done) = (program.is(top, turn), program.is(bottom, next));
        program.write(after, sum);
        program.ends(&[Term::Br(top), Term::CondBr(some, sometimes, bottom), Term::Br(bottom), Term::CondBr(done, after, top), Term::Ret]);
        optimise(&mut program.air, 0);
        program.block_of(read)
    }

    #[test]
    fn a_read_every_turn_makes_alike_is_made_before_its_loop() {
        assert_eq!(read_in_a_loop(|_, _| {}, false), Some(0));
        assert_eq!(read_in_a_loop(|program, turn| program.write(3, turn), false), Some(1), "the loop writes");
        assert_eq!(read_in_a_loop(|_, _| {}, true), Some(2), "not every turn makes it");
    }

    #[test]
    fn a_read_is_made_where_its_value_is_needed() {
        let [first, needs_it, last] = [0, 1, 2];
        let made_in = |writes_first: bool, last_needs_it: bool| {
            let mut program = Program::new(3);
            let read = program.read(first, 8);
            let zero = program.air.c_i32(0);
            if writes_first {
                program.write(first, NUMBER);
            }
            let some = program.is(first, zero);
            program.write(needs_it, read);
            program.write(last, if last_needs_it { read } else { NUMBER });
            program.ends(&[Term::CondBr(some, needs_it, last), Term::Br(last), Term::Ret]);
            optimise(&mut program.air, 0);
            program.block_of(read)
        };
        assert_eq!(made_in(false, false), Some(needs_it));
        assert_eq!(made_in(true, false), Some(first), "what it reads may be written");
        assert_eq!(made_in(false, true), Some(first), "every way needs it");
    }

    #[test]
    fn a_read_does_not_go_into_a_loop() {
        let [first, turns, last] = [0, 1, 2];
        let mut program = Program::new(3);
        let read = program.read(first, 8);
        let zero = program.air.c_i32(0);
        let (enter, again) = (program.is(first, zero), program.is(turns, read));
        program.write(last, NUMBER);
        program.ends(&[Term::CondBr(enter, turns, last), Term::CondBr(again, turns, last), Term::Ret]);
        optimise(&mut program.air, 0);
        assert_eq!(program.block_of(read), Some(first));
    }

    #[test]
    fn a_texture_waits_only_where_the_program_names_the_level() {
        let mut program = Program::new(1);
        let (word, float, truth) = (program.word, program.air.f32(), program.air.i1());
        let sample = program.air.declare_fn("air.sample_texture_2d.v4f32", word, vec![truth, float, float, word], 5);
        let write = program.air.declare_fn("air.write_texture_2d.v4f32", word, vec![word], 5);
        let (level, zero) = (program.air.c_f32(0), program.air.c_i32(0));
        let [named, own] = [true, false].map(|named| {
            let named = program.air.c_i1(named);
            program.air.new_inst(word, Op::Call { func: sample, args: vec![named, level, level, zero] })
        });
        let lanes = program.air.declare_fn("air.simd_broadcast_first.u.i32", word, vec![word], 1);
        let barrier = program.air.declare_fn("air.wg.barrier", word, vec![word], 1);
        let [written, asked, waited] =
            [write, lanes, barrier].map(|func| program.air.new_inst(word, Op::Call { func, args: vec![zero] }));
        let calls = [named, own, written, asked, waited];
        assert_eq!(calls.map(|id| can_wait(&program.air, id)), [true, false, false, false, false]);
        assert_eq!(calls.map(|id| may_change_memory(&program.air, id)), [false, false, true, false, true]);
    }
}
