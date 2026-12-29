//! The arithmetic a corner's position is made of stays as it is written.
//!
//! The game draws a shape several times, each time with another program (depth first, colours
//! after it), and asks for the same depth. Arithmetic that may be reordered is reordered
//! differently in each of them, and parts of the shape then lie behind themselves.

use std::collections::{HashMap, HashSet};

use super::bitcode::{AirModule, Op, V};
use super::opt::for_each_op_val;

/// Takes the freedom to reorder from everything the positions depend on. `position_slots` are
/// the variables a vertex program returns its position from; a mesh program hands it to a call.
pub(super) fn keep_positions_exact(air: &mut AirModule, position_slots: &[V]) {
    let mut stored: HashMap<V, Vec<V>> = HashMap::new();
    let mut to_follow = Vec::new();
    for id in 0..air.insts_len() as u32 {
        match &air.inst(id).op {
            Op::Store { ptr, val, .. } => {
                if let Some(variable) = variable_of(air, *ptr) {
                    stored.entry(variable).or_default().push(*val);
                }
            }
            Op::Call { func, args } if air.funcs()[*func as usize].name == "air.set_position_mesh" => {
                to_follow.extend(args.last());
            }
            _ => {}
        }
    }
    for slot in position_slots {
        to_follow.extend(variable_of(air, *slot).and_then(|variable| stored.get(&variable)).into_iter().flatten());
    }

    let mut followed = HashSet::new();
    while let Some(value) = to_follow.pop() {
        let V::Inst(id) = value else { continue };
        if !followed.insert(id) {
            continue;
        }
        if let Op::Bin { fast_math, .. } = &mut air.inst_mut(id).op {
            *fast_math = 0;
        }
        let op = &air.inst(id).op;
        for_each_op_val(op, |operand| to_follow.push(operand));
        if let Op::Load { ptr, .. } = op {
            to_follow.extend(variable_of(air, *ptr).and_then(|variable| stored.get(&variable)).into_iter().flatten());
        }
    }
}

/// The program's own variable, or the memory of its group, that `ptr` points into.
fn variable_of(air: &AirModule, mut ptr: V) -> Option<V> {
    loop {
        match ptr {
            V::Global(_) => return (air.ptr_space(ptr) == Some(3)).then_some(ptr),
            V::Inst(id) => match &air.inst(id).op {
                Op::Alloca { .. } => return Some(ptr),
                Op::Gep { ptr: base, .. } | Op::Cast { v: base, .. } => ptr = *base,
                _ => return None,
            },
            _ => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::bitcode::BinOp;
    use super::*;

    #[test]
    fn only_what_the_position_is_made_of_loses_its_freedom() {
        const FREE: u64 = 0xf8;
        let mut air = AirModule::new();
        let (float, int) = (air.f32(), air.i32());
        air.define_entry("main", vec![float]);
        let block = air.add_block();
        let (pointer, one) = (air.ptr(float, 0), air.c_i32(1));
        let variable = |air: &mut AirModule| air.emit(block, pointer, Op::Alloca { value_ty: float, size_ty: int, size: one, align_log2: 2 });
        let (position, between, colour) = (variable(&mut air), variable(&mut air), variable(&mut air));
        let twice = |air: &mut AirModule, value: V| air.emit(block, float, Op::Bin { op: BinOp::Add, a: value, b: value, fast_math: FREE });
        let store = |air: &mut AirModule, ptr: V, val: V| {
            let void = air.void();
            air.emit(block, void, Op::Store { ptr, val, align_log2: 2, volatile: false });
        };
        let first = twice(&mut air, V::Arg(0));
        store(&mut air, between, first);
        let read = air.emit(block, float, Op::Load { ptr: between, align_log2: 2, volatile: false });
        let second = twice(&mut air, read);
        store(&mut air, position, second);
        let of_the_colour = twice(&mut air, first);
        store(&mut air, colour, of_the_colour);

        keep_positions_exact(&mut air, &[position]);

        let freedom = |value: V| match value {
            V::Inst(id) => match air.inst(id).op {
                Op::Bin { fast_math, .. } => fast_math,
                _ => unreachable!(),
            },
            _ => unreachable!(),
        };
        assert_eq!([first, second, of_the_colour].map(freedom), [0, 0, FREE]);
    }
}
