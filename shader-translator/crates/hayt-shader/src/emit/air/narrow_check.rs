//! The question whether a read lies in its buffer, asked on 32 bits.
//!
//! The lowering compares the offset of a read with the length of its buffer, both 64 bits wide, and
//! the offset is an index of 32 bits times the size of an element plus where the field starts. The
//! GPU has registers of 32 bits: the product and the comparison on 64 take several steps, in every
//! pass of a loop that reads a buffer. Here the index is compared with the count of elements that
//! start inside the buffer, which is worked out from the length alone and so once. The answer is
//! the same for every index and length:
//! `index * stride + start < length` holds exactly where `start < length` and
//! `index < (length - start - 1) / stride + 1`. A fixed offset is compared with the length itself.

use super::bitcode::{AirModule, BinOp, CastOp, Op, TypeDef, V};

/// Unsigned less than and unsigned greater than, as comparisons are numbered.
const LESS: u8 = 36;
const GREATER: u8 = 34;

/// An offset as the lowering builds it.
struct Offset {
    index: V,
    stride: i32,
    start: i32,
}

fn op_of(air: &AirModule, value: V) -> Option<&Op> {
    let V::Inst(id) = value else { return None };
    Some(&air.inst(id).op)
}

/// What is widened from 32 bits to make `value`.
fn widened(air: &AirModule, value: V) -> Option<V> {
    let Op::Cast { op: CastOp::ZExt, v } = *op_of(air, value)? else { return None };
    matches!(air.type_def(air.value_ty(v)?), TypeDef::Int(32)).then_some(v)
}

/// A fixed offset counts as the start of the element with index zero.
fn offset_of(air: &mut AirModule, mut value: V) -> Option<Offset> {
    let fits = |number: i64| i32::try_from(number).ok().filter(|number| *number >= 0);
    if let Some(fixed) = air.const_int(value) {
        return Some(Offset { index: air.c_i32(0), stride: 1, start: fits(fixed)? });
    }
    let (mut stride, mut start) = (1, 0);
    if let Some(Op::Bin { op: BinOp::Add, a, b, .. }) = op_of(air, value) {
        (value, start) = (*a, air.const_int(*b)?);
    }
    if let Some(Op::Bin { op: BinOp::Mul, a, b, .. }) = op_of(air, value) {
        (value, stride) = (*a, air.const_int(*b)?);
    }
    Some(Offset { index: widened(air, value)?, stride: fits(stride).filter(|stride| *stride > 0)?, start: fits(start)? })
}

/// The comparisons of the program that can be asked on 32 bits: where each stands and what it asks.
fn questions(air: &mut AirModule) -> Vec<(usize, usize, Offset, V)> {
    let mut found = Vec::new();
    for block in 0..air.blocks.len() {
        for place in 0..air.blocks[block].body.len() {
            let Op::Cmp { pred: LESS, a, b } = air.inst(air.blocks[block].body[place]).op else { continue };
            if let (Some(offset), Some(length)) = (offset_of(air, a), widened(air, b)) {
                found.push((block, place, offset, length));
            }
        }
    }
    found
}

pub(super) fn ask_on_32_bits(air: &mut AirModule) {
    let (word, truth) = (air.i32(), air.i1());
    // From the last to the first, so that the places of the earlier ones in a block stay.
    for (block, place, offset, length) in questions(air).into_iter().rev() {
        let asked = air.blocks[block].body[place];
        if air.const_int(offset.index) == Some(0) {
            let start = air.c_i32(offset.start);
            air.inst_mut(asked).op = Op::Cmp { pred: GREATER, a: length, b: start };
            continue;
        }
        let mut before = Vec::new();
        let mut step = |air: &mut AirModule, ty, op| {
            let id = air.new_inst(ty, op);
            before.push(id);
            V::Inst(id)
        };
        let count = if (offset.stride, offset.start) == (1, 0) {
            length
        } else {
            let (start, past_start, stride) = (air.c_i32(offset.start), air.c_i32(offset.start + 1), air.c_i32(offset.stride));
            let (one, none) = (air.c_i32(1), air.c_i32(0));
            let any = step(air, truth, Op::Cmp { pred: GREATER, a: length, b: start });
            let room = step(air, word, Op::Bin { op: BinOp::Sub, a: length, b: past_start, fast_math: 0 });
            let whole = step(air, word, Op::Bin { op: BinOp::UDiv, a: room, b: stride, fast_math: 0 });
            let count = step(air, word, Op::Bin { op: BinOp::Add, a: whole, b: one, fast_math: 0 });
            step(air, word, Op::Select { cond: any, t: count, f: none })
        };
        air.inst_mut(asked).op = Op::Cmp { pred: LESS, a: offset.index, b: count };
        air.blocks[block].body.splice(place..place, before);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::emit::air::bitcode::Term;

    /// The answer of the comparison on 64 bits, by the numbers.
    fn inside(index: u32, stride: u32, start: u32, length: u32) -> bool {
        u64::from(index) * u64::from(stride) + u64::from(start) < u64::from(length)
    }

    /// The answer as the pass asks it, by the numbers.
    fn inside_on_32_bits(index: u32, stride: u32, start: u32, length: u32) -> bool {
        let count = if length > start { (length - start - 1) / stride + 1 } else { 0 };
        index < count
    }

    #[test]
    fn the_answer_on_32_bits_is_the_answer_on_64() {
        let edges = [0, 1, 2, 3, 11, 12, 13, 23, 24, 25, 4095, 4096, 0x7fff_ffff, 0x8000_0000, u32::MAX - 12, u32::MAX - 1, u32::MAX];
        for stride in [1, 2, 4, 12, 16, 4096, 0x7fff_ffff] {
            for start in [0, 1, 4, 8, 12, 0x7fff_fffe] {
                for length in edges {
                    for index in edges {
                        assert_eq!(inside_on_32_bits(index, stride, start, length), inside(index, stride, start, length), "{index} * {stride} + {start} < {length}");
                    }
                }
            }
        }
    }

    /// A program that asks whether `index * 12 + 4` lies under a length, both widened.
    fn program() -> (AirModule, V) {
        let mut air = AirModule::new();
        let (word, long, truth) = (air.i32(), air.i64(), air.i1());
        air.define_entry("main", vec![word, word]);
        let block = air.add_block();
        let (stride, start) = (air.c_i64(12), air.c_i64(4));
        let index = air.emit(block, long, Op::Cast { op: CastOp::ZExt, v: V::Arg(0) });
        let scaled = air.emit(block, long, Op::Bin { op: BinOp::Mul, a: index, b: stride, fast_math: 0 });
        let offset = air.emit(block, long, Op::Bin { op: BinOp::Add, a: scaled, b: start, fast_math: 0 });
        let length = air.emit(block, long, Op::Cast { op: CastOp::ZExt, v: V::Arg(1) });
        let asked = air.emit(block, truth, Op::Cmp { pred: LESS, a: offset, b: length });
        air.terminate(block, Term::Ret);
        (air, asked)
    }

    #[test]
    fn a_question_about_an_index_and_a_length_of_32_bits_is_asked_on_32() {
        let (mut air, asked) = program();
        ask_on_32_bits(&mut air);
        let Some(Op::Cmp { pred: LESS, a, b }) = op_of(&air, asked) else { panic!("no comparison") };
        assert_eq!(*a, V::Arg(0));
        let Some(Op::Select { t, .. }) = op_of(&air, *b) else { panic!("no count") };
        assert!(matches!(op_of(&air, *t), Some(Op::Bin { op: BinOp::Add, .. })));
        let V::Inst(asked) = asked else { panic!() };
        assert_eq!(air.blocks[0].body.last(), Some(&asked), "the count stands before the question");
    }

    #[test]
    fn a_fixed_offset_is_compared_with_the_length_on_32_bits() {
        let mut air = AirModule::new();
        let (word, long, truth) = (air.i32(), air.i64(), air.i1());
        air.define_entry("main", vec![word]);
        let block = air.add_block();
        let fixed = air.c_i64(2412);
        let length = air.emit(block, long, Op::Cast { op: CastOp::ZExt, v: V::Arg(0) });
        let asked = air.emit(block, truth, Op::Cmp { pred: LESS, a: fixed, b: length });
        air.terminate(block, Term::Ret);
        ask_on_32_bits(&mut air);
        assert!(matches!(op_of(&air, asked), Some(Op::Cmp { pred: GREATER, a: V::Arg(0), b }) if air.const_int(*b) == Some(2412)));
    }

    /// A program that gives a value back, as a pixel or vertex program does: one where the read lies inside, nothing outside.
    fn program_with_a_result() -> (AirModule, V) {
        let mut air = AirModule::new();
        let (word, long, truth) = (air.i32(), air.i64(), air.i1());
        air.define_entry_with_ret("main", word, vec![word, word]);
        let block = air.add_block();
        let (stride, one, none) = (air.c_i64(16), air.c_i32(1), air.c_i32(0));
        let index = air.emit(block, long, Op::Cast { op: CastOp::ZExt, v: V::Arg(0) });
        let offset = air.emit(block, long, Op::Bin { op: BinOp::Mul, a: index, b: stride, fast_math: 0 });
        let length = air.emit(block, long, Op::Cast { op: CastOp::ZExt, v: V::Arg(1) });
        let asked = air.emit(block, truth, Op::Cmp { pred: LESS, a: offset, b: length });
        let result = air.emit(block, word, Op::Select { cond: asked, t: one, f: none });
        air.terminate(block, Term::RetVal(result));
        (air, asked)
    }

    fn is_asked_on_64_bits(air: &AirModule, asked: V) -> bool {
        let Some(Op::Cmp { a, .. }) = op_of(air, asked) else { panic!("no comparison") };
        matches!(air.type_def(air.value_ty(*a).unwrap()), TypeDef::Int(64))
    }

    #[test]
    fn the_option_reaches_a_program_with_a_result_through_the_passes_of_every_program() {
        let (mut air, asked) = program_with_a_result();
        {
            let _on = crate::emit::air::ChecksOn32BitsScope::new(true);
            crate::emit::air::opt::optimise(&mut air, 0);
        }
        assert!(!is_asked_on_64_bits(&air, asked));
        let Some(Term::RetVal(result)) = air.blocks[0].term else { panic!("no result") };
        assert!(matches!(op_of(&air, result), Some(Op::Select { cond, .. }) if *cond == asked), "the result still hangs on the question");
    }

    #[test]
    fn without_the_option_the_question_stays_as_the_lowering_wrote_it() {
        let (mut air, asked) = program_with_a_result();
        crate::emit::air::opt::optimise(&mut air, 0);
        assert!(is_asked_on_64_bits(&air, asked));
    }

    #[test]
    fn a_question_about_an_offset_of_64_bits_stays() {
        let mut air = AirModule::new();
        let (long, truth) = (air.i64(), air.i1());
        air.define_entry("main", vec![long, long]);
        let block = air.add_block();
        let asked = air.emit(block, truth, Op::Cmp { pred: LESS, a: V::Arg(0), b: V::Arg(1) });
        air.terminate(block, Term::Ret);
        ask_on_32_bits(&mut air);
        assert!(matches!(op_of(&air, asked), Some(Op::Cmp { a: V::Arg(0), b: V::Arg(1), .. })));
    }
}
