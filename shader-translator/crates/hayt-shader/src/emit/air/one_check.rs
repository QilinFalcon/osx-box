//! One length check for the reads of a buffer that lie a fixed way apart, instead of one for each.
//!
//! The lowering asks before every read whether it lies in its buffer. A program that takes its
//! numbers from one buffer, or the fields of one record, asks the same question over and over, and
//! no two of its reads can become one, since each has an address chosen apart. Here the furthest
//! read of a block asks for all of that block, and for the blocks that run only after it.
//!
//! What a buffer that is too short gives changes in one way: the reads that share a check give
//! nothing together. A read that may not run shares its check with none that runs without it.

use std::collections::HashMap;

use super::bitcode::{AirModule, BinOp, CastOp, Op, TypeDef, V};
use super::opt::AirDom;

/// Unsigned less than, as a comparison is numbered.
const LESS: u8 = 36;

/// A read that is outside goes this far at most from address zero, where nothing is mapped.
const FURTHEST: i64 = 16 * 1024;

/// What reads have to share to share a check.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Place {
    start: V,
    size: V,
    /// The 32 bits known only to the running program that are added to a fixed offset.
    record: Option<V>,
}

/// A choice between the place of a read and address zero.
struct Read {
    choice: u32,
    offset: i64,
}

struct Check {
    block: usize,
    nearest: i64,
    furthest: i64,
    /// Where the nearest of its reads goes, or address zero.
    at: V,
}

impl Check {
    fn covers(&self, nearest: i64, furthest: i64) -> bool {
        self.nearest <= nearest && furthest <= self.furthest
    }
}

fn op_of(air: &AirModule, value: V) -> Option<&Op> {
    let V::Inst(id) = value else { return None };
    Some(&air.inst(id).op)
}

/// An offset as the part known only to the running program and what is added to it.
fn parts_of(air: &AirModule, offset: V) -> Option<(Option<V>, i64)> {
    if let Some(offset) = air.const_int(offset) {
        return Some((None, offset));
    }
    let (mut at, mut added) = (offset, 0);
    let plus = |value: V| match op_of(air, value) {
        Some(Op::Bin { op: BinOp::Add, a, b, .. }) => Some((*a, air.const_int(*b)?)),
        _ => None,
    };
    while let Some((rest, more)) = plus(at) {
        (at, added) = (rest, added + more);
    }
    let Op::Cast { op: CastOp::ZExt, v } = *op_of(air, at)? else { return None };
    if !matches!(air.type_def(air.value_ty(v)?), TypeDef::Int(32)) {
        return None;
    }
    at = v;
    while let Some((rest, more)) = plus(at) {
        (at, added) = (rest, added + i64::from(more as i32));
    }
    Some((Some(at), added))
}

fn read_of(air: &AirModule, choice: u32) -> Option<(Place, Read)> {
    let Op::Select { cond, t: inside, f: outside } = air.inst(choice).op else { return None };
    let Op::Cast { op: CastOp::IntToPtr, v: elsewhere } = *op_of(air, outside)? else { return None };
    let Op::Cmp { pred: LESS, a: asked, b: size } = *op_of(air, cond)? else { return None };
    if air.const_int(elsewhere) != Some(0) {
        return None;
    }
    let (record, offset) = parts_of(air, asked)?;
    if record.is_none() && !(0..FURTHEST).contains(&offset) || i32::try_from(offset).is_err() {
        return None;
    }
    let start = match op_of(air, inside) {
        Some(Op::Gep { pointee, ptr, indices, .. })
            if matches!(air.type_def(*pointee), TypeDef::Int(8)) && indices.len() == 1 && indices[0] == asked =>
        {
            *ptr
        }
        _ if air.const_int(asked) == Some(0) => inside,
        _ => return None,
    };
    Some((Place { start, size, record }, Read { choice, offset }))
}

/// Asks for everything from `nearest` to `furthest` in front of the read `first`.
fn ask(air: &mut AirModule, block: usize, place: Place, (nearest, furthest): (i64, i64), first: u32) -> Option<V> {
    let Op::Select { f: outside, .. } = air.inst(first).op else { return None };
    let (byte, truth, word, long) = (air.i8(), air.i1(), air.i32(), air.i64());
    let pointer = air.inst(first).ty;
    let mut made = Vec::new();
    let mut add = |air: &mut AirModule, ty, op| {
        made.push(air.new_inst(ty, op));
        V::Inst(made[made.len() - 1])
    };
    let (at, last) = match place.record {
        None => (place.start, air.c_i64(furthest)),
        Some(record) => {
            // The sum has 32 bits, as the program's own has, and only what comes on top has 64: a
            // record whose number is below zero lies outside with all of its fields.
            let nearest_of = air.c_i32(nearest as i32);
            let sum = add(air, word, Op::Bin { op: BinOp::Add, a: record, b: nearest_of, fast_math: 0 });
            let sum = add(air, long, Op::Cast { op: CastOp::ZExt, v: sum });
            let at = add(air, pointer, Op::Gep { inbounds: false, pointee: byte, ptr: place.start, indices: vec![sum] });
            let more = air.c_i64(furthest - nearest);
            (at, add(air, long, Op::Bin { op: BinOp::Add, a: sum, b: more, fast_math: 0 }))
        }
    };
    let is_inside = add(air, truth, Op::Cmp { pred: LESS, a: last, b: place.size });
    let choice = add(air, pointer, Op::Select { cond: is_inside, t: at, f: outside });
    let body = &mut air.blocks[block].body;
    let before = body.iter().position(|id| *id == first)?;
    body.splice(before..before, made);
    Some(choice)
}

/// The nearest and the furthest of the reads. Those at fixed places count from the buffer's start.
fn reach_of(place: Place, reads: &[Read]) -> (i64, i64) {
    let offsets = || reads.iter().map(|read| read.offset);
    let nearest = if place.record.is_some() { offsets().min().unwrap_or(0) } else { 0 };
    (nearest, offsets().max().unwrap_or(0))
}

pub(super) fn share_the_checks(air: &mut AirModule) {
    if air.blocks.is_empty() {
        return;
    }
    let dom = AirDom::compute(air);
    let byte = air.i8();
    let mut checks: HashMap<Place, Vec<Check>> = HashMap::new();
    for &block in dom.order() {
        // In the order of the first read of each, so that a program always comes out the same.
        let mut places: Vec<(Place, Vec<Read>)> = Vec::new();
        for &id in &air.blocks[block].body {
            let Some((place, read)) = read_of(air, id) else { continue };
            match places.iter_mut().find(|(of, _)| *of == place) {
                Some((_, reads)) => reads.push(read),
                None => places.push((place, vec![read])),
            }
        }
        for (place, reads) in places {
            let (nearest, furthest) = reach_of(place, &reads);
            if furthest - nearest >= FURTHEST {
                continue;
            }
            let checked = checks.entry(place).or_default();
            let asked = checked.iter().find(|check| check.covers(nearest, furthest) && dom.dominates(check.block, block));
            let (nearest, at) = match asked {
                Some(check) => (check.nearest, check.at),
                None => {
                    // The check of a single read of a record stays as it is, and others may use it.
                    let alone = place.record.is_some() && reads.len() == 1;
                    let first = reads[0].choice;
                    let at = if alone { V::Inst(first) } else {
                        let Some(at) = ask(air, block, place, (nearest, furthest), first) else { continue };
                        at
                    };
                    checked.push(Check { block, nearest, furthest, at });
                    if alone {
                        continue;
                    }
                    (nearest, at)
                }
            };
            for read in reads {
                let offset = air.c_i64(read.offset - nearest);
                air.inst_mut(read.choice).op = Op::Gep { inbounds: false, pointee: byte, ptr: at, indices: vec![offset] };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::bitcode::{Term, Ty};
    use super::*;

    struct Program {
        air: AirModule,
        i8_p1: Ty,
    }

    impl Program {
        /// With two buffers and the length of each.
        fn new() -> Self {
            let mut air = AirModule::new();
            let (byte, long, word) = (air.i8(), air.i64(), air.i32());
            let i8_p1 = air.ptr(byte, 1);
            air.define_entry("main", vec![i8_p1, long, i8_p1, long, word]);
            Self { air, i8_p1 }
        }

        /// As the lowering writes a read, or a write, which goes elsewhere.
        fn access(&mut self, block: usize, buffer: u32, offset: V, elsewhere: i64) -> V {
            let (byte, truth, word) = (self.air.i8(), self.air.i1(), self.air.i32());
            let (start, size) = (V::Arg(2 * buffer), V::Arg(2 * buffer + 1));
            let at = match self.air.const_int(offset) {
                Some(0) => start,
                _ => self.air.emit(block, self.i8_p1, Op::Gep { inbounds: false, pointee: byte, ptr: start, indices: vec![offset] }),
            };
            let cond = self.air.emit(block, truth, Op::Cmp { pred: LESS, a: offset, b: size });
            let elsewhere = self.air.c_i64(elsewhere);
            let outside = self.air.emit(block, self.i8_p1, Op::Cast { op: CastOp::IntToPtr, v: elsewhere });
            let chosen = self.air.emit(block, self.i8_p1, Op::Select { cond, t: at, f: outside });
            let word_p1 = self.air.ptr(word, 1);
            let ptr = self.air.emit(block, word_p1, Op::Cast { op: CastOp::Bitcast, v: chosen });
            self.air.emit(block, word, Op::Load { ptr, align_log2: 2, volatile: false });
            chosen
        }

        fn read(&mut self, block: usize, buffer: u32, offset: i64) -> V {
            let offset = self.air.c_i64(offset);
            self.access(block, buffer, offset, 0)
        }

        /// A read of a field of the record that starts where the program's last argument says.
        fn field(&mut self, block: usize, offset: i32) -> V {
            let (word, long) = (self.air.i32(), self.air.i64());
            let offset = self.air.c_i32(offset);
            let sum = self.air.emit(block, word, Op::Bin { op: BinOp::Add, a: V::Arg(4), b: offset, fast_math: 0 });
            let sum = self.air.emit(block, long, Op::Cast { op: CastOp::ZExt, v: sum });
            self.access(block, 0, sum, 0)
        }

        /// What a read asks: the check its address comes from, how far that looks, and its own place.
        fn asks(&self, read: V) -> (V, i64, i64) {
            let Some(Op::Gep { ptr, indices, .. }) = op_of(&self.air, read) else { panic!("not shared") };
            let Some(Op::Select { cond, .. }) = op_of(&self.air, *ptr) else { panic!("no check") };
            let Some(Op::Cmp { a, .. }) = op_of(&self.air, *cond) else { panic!("no comparison") };
            (*ptr, parts_of(&self.air, *a).unwrap().1, self.air.const_int(indices[0]).unwrap())
        }
    }

    #[test]
    fn the_furthest_read_of_a_block_asks_for_all_of_them() {
        let mut program = Program::new();
        let block = program.air.add_block();
        let reads = [16, 400, 0].map(|offset| program.read(block, 0, offset));
        let of_the_other = program.read(block, 1, 8);
        program.air.terminate(block, Term::Ret);
        share_the_checks(&mut program.air);
        let asked = reads.map(|read| program.asks(read));
        assert_eq!(asked.map(|(_, furthest, offset)| (furthest, offset)), [(400, 16), (400, 400), (400, 0)]);
        assert!(asked.iter().all(|(check, ..)| *check == asked[0].0));
        assert_eq!(program.asks(of_the_other).1, 8, "another buffer has its own length");
        let place = |value| program.air.blocks[block].body.iter().position(|id| V::Inst(*id) == value).unwrap();
        assert!(place(asked[0].0) < place(reads[0]), "it is asked before the first read");
    }

    /// Works out what an offset comes to where the record starts at `start`.
    fn offset_at(air: &AirModule, value: V, start: u32) -> u64 {
        match value {
            V::Const(_) => air.const_int(value).unwrap() as u64,
            V::Arg(4) => u64::from(start),
            _ => match *op_of(air, value).unwrap() {
                Op::Cast { op: CastOp::ZExt, v } => offset_at(air, v, start) & 0xffff_ffff,
                Op::Bin { op: BinOp::Add, a, b, .. } => offset_at(air, a, start).wrapping_add(offset_at(air, b, start)),
                _ => panic!("no offset"),
            },
        }
    }

    #[test]
    fn the_fields_of_a_record_share_a_check_that_no_start_gets_past() {
        let mut program = Program::new();
        let [first, then] = [(); 2].map(|()| program.air.add_block());
        let fields = [40, 8, 44].map(|offset| (offset, program.field(first, offset)));
        let later = (12, program.field(then, 12));
        program.air.terminate(first, Term::Br(then));
        program.air.terminate(then, Term::Ret);
        share_the_checks(&mut program.air);
        let air = &program.air;
        let shared = program.asks(later.1).0;
        let Some(Op::Select { cond, t: at, .. }) = op_of(air, shared) else { panic!("no check") };
        let Some(Op::Cmp { a: asked, .. }) = op_of(air, *cond) else { panic!("no comparison") };
        let Some(Op::Gep { indices, .. }) = op_of(air, *at) else { panic!("no place") };
        const SIZE: u64 = 4096;
        for start in [0, 100, 4051, 4052, 4096, u32::MAX, u32::MAX - 7, u32::MAX - 20, u32::MAX - 44] {
            let is_inside = offset_at(air, *asked, start) < SIZE;
            for (offset, read) in fields.into_iter().chain([later]) {
                let (check, _, more) = program.asks(read);
                assert_eq!(check, shared);
                let goes_to = offset_at(air, indices[0], start) + more as u64;
                assert!(!is_inside || goes_to < SIZE, "a record at {start} reads at {goes_to}");
                assert!(!is_inside || goes_to == u64::from(start.wrapping_add(offset as u32)), "a record at {start}");
            }
        }
        assert!(offset_at(air, *asked, 4051) < SIZE && offset_at(air, *asked, 4052) >= SIZE);
    }

    #[test]
    fn a_read_that_may_not_run_asks_for_itself_alone() {
        let mut program = Program::new();
        let [before, perhaps, after] = [(); 3].map(|()| program.air.add_block());
        let first = program.read(before, 0, 64);
        let near = program.read(perhaps, 0, 32);
        let far = program.read(perhaps, 1, 900);
        let last = [program.read(after, 0, 16), program.read(after, 1, 4)];
        let cond = program.air.c_i1(true);
        program.air.terminate(before, Term::CondBr(cond, perhaps, after));
        program.air.terminate(perhaps, Term::Br(after));
        program.air.terminate(after, Term::Ret);
        share_the_checks(&mut program.air);
        let check = program.asks(first);
        assert_eq!((check.1, program.asks(near).0, program.asks(last[0]).0), (64, check.0, check.0), "what ran before has asked");
        assert_eq!((program.asks(far).1, program.asks(last[1]).1), (900, 4), "the far read says nothing of the one behind it");
    }

    #[test]
    fn writes_and_places_not_known_or_too_far_stay_as_they_are() {
        let mut program = Program::new();
        let block = program.air.add_block();
        let near = program.air.c_i64(8);
        let left = [program.access(block, 0, near, 1024), program.access(block, 0, V::Arg(3), 0), program.read(block, 0, FURTHEST), program.field(block, 4)];
        program.air.terminate(block, Term::Ret);
        share_the_checks(&mut program.air);
        assert!(left.into_iter().all(|value| matches!(op_of(&program.air, value), Some(Op::Select { .. }))));
    }
}
