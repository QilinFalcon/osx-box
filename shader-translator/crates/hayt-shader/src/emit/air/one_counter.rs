//! Two counters of a loop that count alike become one.
//!
//! The lowering counts the passes of every loop, to leave one that does not end. Many loops of the
//! console count their passes themselves, from the same start and by the same step: then two
//! values go round the loop that are equal in every pass. Here the second is taken from the first.
//! Its step stays where it stands, as a step of the first: the first's own may come after a use.
//! The same results.
//!
//! The lowering's limit then asks about the counter the loop's own end asks about, and where
//! nothing else asks for it, it joins that end: a loop that ends at a count the program brings ends
//! at the lesser of that count and the limit, and one that ends at a fixed count under the limit
//! has no use for the limit at all.

use super::bitcode::{AirModule, BinOp, Op, Term, V};
use super::opt::{apply_repl, map_op_vals};

/// Comparisons as they are numbered: equal, unsigned at least, signed at least, signed less.
const EQUAL: u8 = 32;
const AT_LEAST: u8 = 35;
const AT_LEAST_SIGNED: u8 = 39;
const LESS_SIGNED: u8 = 40;

/// Whether `first` and `second` come round the loop with the same, or with steps of the two alike.
fn alike(air: &AirModule, first: u32, second: u32, came: V, comes: V) -> bool {
    if came == comes {
        return true;
    }
    let (V::Inst(one), V::Inst(other)) = (came, comes) else { return false };
    let (Op::Bin { op, a, b, fast_math }, Op::Bin { op: op_2, a: a_2, b: b_2, fast_math: fast_math_2 }) = (&air.inst(one).op, &air.inst(other).op) else {
        return false;
    };
    let same_step = b == b_2 || air.const_int(*b).is_some() && air.const_int(*b) == air.const_int(*b_2);
    let same_kind = *op as u8 == *op_2 as u8 && fast_math == fast_math_2 && air.inst(one).ty == air.inst(other).ty;
    same_kind && same_step && *a == V::Inst(first) && *a_2 == V::Inst(second)
}

fn count_alike(air: &AirModule, first: u32, second: u32) -> bool {
    let (Op::Phi(of_first), Op::Phi(of_second)) = (&air.inst(first).op, &air.inst(second).op) else { return false };
    let came_alike = |(came, from): &(V, usize)| {
        of_second.iter().find(|(_, from_2)| from_2 == from).is_some_and(|(comes, _)| alike(air, first, second, *came, *comes))
    };
    air.inst(first).ty == air.inst(second).ty && of_first.len() == of_second.len() && of_first.iter().all(came_alike)
}

fn op_of(air: &AirModule, value: V) -> Option<&Op> {
    let V::Inst(id) = value else { return None };
    Some(&air.inst(id).op)
}

/// The counter `value` is the next step of: one that starts at zero and goes up by one a pass.
fn counter_of(air: &AirModule, value: V) -> Option<u32> {
    let Op::Bin { op: BinOp::Add, a: V::Inst(counter), b, .. } = *op_of(air, value)? else { return None };
    let Op::Phi(comes) = &air.inst(counter).op else { return None };
    let is_step = |came: V| matches!(op_of(air, came), Some(Op::Bin { op: BinOp::Add, a, b, .. }) if *a == V::Inst(counter) && air.const_int(*b) == Some(1));
    let from_zero_by_one = comes.len() == 2 && comes.iter().all(|(came, _)| air.const_int(*came) == Some(0) || is_step(*came));
    (air.const_int(b) == Some(1) && from_zero_by_one && comes.iter().any(|(came, _)| is_step(*came))).then_some(counter)
}

/// What is negated to make `value`.
fn negated(air: &AirModule, value: V) -> Option<V> {
    let Op::Bin { op: BinOp::Xor, a, b, .. } = *op_of(air, value)? else { return None };
    (air.const_int(b).is_some_and(|one| one & 1 == 1)).then_some(a)
}

fn uses(air: &AirModule) -> Vec<u32> {
    let mut uses = vec![0; air.insts_len()];
    let mut count = |value: V| {
        if let V::Inst(id) = value {
            uses[id as usize] += 1;
        }
        value
    };
    for block in &air.blocks {
        for &id in block.phis.iter().chain(&block.body) {
            map_op_vals(&mut air.inst(id).op.clone(), &mut count);
        }
        if let Some(Term::CondBr(test, ..) | Term::RetVal(test)) = block.term {
            count(test);
        }
    }
    uses
}

/// A loop goes on while neither its own end nor the limit is reached: `goes_on` is that question,
/// as the lowering writes it. Given back: the question for the loop's own end, negated, the
/// comparison of the own end and the limit, where the limit can join the own end.
fn joined(air: &AirModule, uses: &[u32], goes_on: u32) -> Option<(V, u32, i64)> {
    let Op::Select { cond, t, f } = air.inst(goes_on).op else { return None };
    if air.const_int(f) != Some(0) {
        return None;
    }
    let limit_of = |not_reached: V| {
        let V::Inst(not_reached_id) = not_reached else { return None };
        let V::Inst(reached) = negated(air, not_reached)? else { return None };
        let Op::Cmp { pred: AT_LEAST, a, b } = air.inst(reached).op else { return None };
        let alone = uses[not_reached_id as usize] == 1 && uses[reached as usize] == 1;
        Some((counter_of(air, a)?, air.const_int(b).filter(|_| alone)?))
    };
    let (own, (counter, limit)) = match (limit_of(t), limit_of(cond)) {
        (Some(limit), _) => (cond, limit),
        (None, Some(limit)) => (t, limit),
        (None, None) => return None,
    };
    let (V::Inst(own_id), V::Inst(end)) = (own, negated(air, own)?) else { return None };
    let Op::Cmp { pred, a, b } = air.inst(end).op else { return None };
    if uses[own_id as usize] != 1 {
        return None;
    }
    let fixed_under_the_limit = pred == EQUAL && air.const_int(b).is_some_and(|count| (1..=limit).contains(&count));
    let same_counter = counter_of(air, a) == Some(counter);
    (same_counter && uses[end as usize] == 1 && (pred == AT_LEAST_SIGNED || fixed_under_the_limit)).then_some((own, end, limit))
}

/// The limit of the lowering joins the loop's own end, where both ask about one counter.
pub(super) fn end_once(air: &mut AirModule) -> bool {
    let uses = uses(air);
    let (word, truth) = (air.i32(), air.i1());
    let mut instead: Vec<Option<V>> = vec![None; air.insts_len()];
    let mut any = false;
    for block in 0..air.blocks.len() {
        for place in (0..air.blocks[block].body.len()).rev() {
            let goes_on = air.blocks[block].body[place];
            let Some((own, end, limit)) = joined(air, &uses, goes_on) else { continue };
            let Op::Cmp { pred, a, b } = air.inst(end).op else { continue };
            if pred == AT_LEAST_SIGNED {
                let Some(at) = air.blocks[block].body.iter().position(|&id| id == end) else { continue };
                let limit = air.c_i32(limit as i32);
                let is_less = air.new_inst(truth, Op::Cmp { pred: LESS_SIGNED, a: b, b: limit });
                let lesser = air.new_inst(word, Op::Select { cond: V::Inst(is_less), t: b, f: limit });
                air.inst_mut(end).op = Op::Cmp { pred, a, b: V::Inst(lesser) };
                air.blocks[block].body.splice(at..at, [is_less, lesser]);
                instead.resize(air.insts_len(), None);
            }
            instead[goes_on as usize] = Some(own);
            any = true;
        }
    }
    if any {
        apply_repl(air, &instead);
    }
    any
}

pub(super) fn count_once(air: &mut AirModule) -> bool {
    let mut instead: Vec<Option<V>> = vec![None; air.insts_len()];
    let mut any = false;
    for block in 0..air.blocks.len() {
        let counters = air.blocks[block].phis.clone();
        for (place, &first) in counters.iter().enumerate() {
            if instead[first as usize].is_some() {
                continue;
            }
            for &second in &counters[place + 1..] {
                if instead[second as usize].is_some() {
                    continue;
                }
                if count_alike(air, first, second) {
                    instead[second as usize] = Some(V::Inst(first));
                    any = true;
                }
            }
        }
    }
    if any {
        apply_repl(air, &instead);
    }
    any
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::emit::air::bitcode::{BinOp, Term};

    /// A loop with two counters from `starts` by `steps`, left when the second reaches the argument.
    fn program(starts: [i32; 2], steps: [i32; 2]) -> (AirModule, [V; 2], [V; 2], V) {
        let mut air = AirModule::new();
        let (word, truth) = (air.i32(), air.i1());
        air.define_entry("main", vec![word]);
        let (before, round, after) = (air.add_block(), air.add_block(), air.add_block());
        air.terminate(before, Term::Br(round));
        let counters = [0, 1].map(|which| {
            let start = air.c_i32(starts[which]);
            air.emit(round, word, Op::Phi(vec![(start, before)]))
        });
        let next = [0, 1].map(|which| {
            let step = air.c_i32(steps[which]);
            air.emit(round, word, Op::Bin { op: BinOp::Add, a: counters[which], b: step, fast_math: 0 })
        });
        for which in [0, 1] {
            let V::Inst(counter) = counters[which] else { panic!() };
            let Op::Phi(comes) = &mut air.inst_mut(counter).op else { panic!() };
            comes.push((next[which], round));
        }
        let goes_on = air.emit(round, truth, Op::Cmp { pred: 36, a: next[1], b: V::Arg(0) });
        air.terminate(round, Term::CondBr(goes_on, round, after));
        air.terminate(after, Term::Ret);
        (air, counters, next, goes_on)
    }

    #[test]
    fn two_counters_from_one_start_by_one_step_are_one() {
        let (mut air, counters, next, goes_on) = program([0, 0], [1, 1]);
        assert!(count_once(&mut air));
        assert_eq!(air.blocks[1].phis.len(), 1);
        let V::Inst(goes_on) = goes_on else { panic!() };
        let Op::Cmp { a: V::Inst(asked), .. } = air.inst(goes_on).op else { panic!("no test") };
        assert_eq!(V::Inst(asked), next[1], "the step stays where it stands");
        let [V::Inst(first), _] = counters else { panic!() };
        assert!(matches!(air.inst(asked).op, Op::Bin { a, .. } if a == V::Inst(first)), "and steps from the counter that is left");
    }

    /// A loop that goes on while its counter's next step is under the argument (or is not `fixed`) and under 16384.
    fn limited(fixed: Option<i32>) -> (AirModule, V) {
        let mut air = AirModule::new();
        let (word, truth) = (air.i32(), air.i1());
        air.define_entry("main", vec![word]);
        let (before, round, after) = (air.add_block(), air.add_block(), air.add_block());
        air.terminate(before, Term::Br(round));
        let (zero, one, limit, yes, no) = (air.c_i32(0), air.c_i32(1), air.c_i32(16384), air.c_i1(true), air.c_i1(false));
        let counter = air.emit(round, word, Op::Phi(vec![(zero, before)]));
        let next = air.emit(round, word, Op::Bin { op: BinOp::Add, a: counter, b: one, fast_math: 0 });
        let V::Inst(counter_id) = counter else { panic!() };
        let Op::Phi(comes) = &mut air.inst_mut(counter_id).op else { panic!() };
        comes.push((next, round));
        let end = match fixed {
            Some(count) => {
                let count = air.c_i32(count);
                air.emit(round, truth, Op::Cmp { pred: EQUAL, a: next, b: count })
            }
            None => air.emit(round, truth, Op::Cmp { pred: AT_LEAST_SIGNED, a: next, b: V::Arg(0) }),
        };
        let not_ended = air.emit(round, truth, Op::Bin { op: BinOp::Xor, a: end, b: yes, fast_math: 0 });
        let reached = air.emit(round, truth, Op::Cmp { pred: AT_LEAST, a: next, b: limit });
        let not_reached = air.emit(round, truth, Op::Bin { op: BinOp::Xor, a: reached, b: yes, fast_math: 0 });
        let goes_on = air.emit(round, truth, Op::Select { cond: not_ended, t: not_reached, f: no });
        air.terminate(round, Term::CondBr(goes_on, round, after));
        air.terminate(after, Term::Ret);
        (air, end)
    }

    #[test]
    fn the_limit_joins_an_end_at_a_count_the_program_brings() {
        let (mut air, end) = limited(None);
        assert!(end_once(&mut air));
        let Some(Op::Cmp { pred: AT_LEAST_SIGNED, b, .. }) = op_of(&air, end) else { panic!("no end") };
        let Some(Op::Select { t: V::Arg(0), f, .. }) = op_of(&air, *b) else { panic!("not the lesser of the two") };
        assert_eq!(air.const_int(*f), Some(16384));
        let Some(Term::CondBr(asked, ..)) = air.blocks[1].term else { panic!() };
        assert_eq!(negated(&air, asked), Some(end), "the loop asks its own end alone");
    }

    #[test]
    fn a_fixed_end_under_the_limit_has_no_use_for_it_and_one_over_it_keeps_it() {
        let (mut air, end) = limited(Some(4));
        assert!(end_once(&mut air));
        let Some(Term::CondBr(asked, ..)) = air.blocks[1].term else { panic!() };
        assert_eq!(negated(&air, asked), Some(end));
        let (mut air, _) = limited(Some(20000));
        assert!(!end_once(&mut air));
    }

    /// A loop with two counters alike in a program that gives the second one's last step back, as a pixel program gives a value.
    fn program_with_a_result() -> AirModule {
        let mut air = AirModule::new();
        let (word, truth) = (air.i32(), air.i1());
        air.define_entry_with_ret("main", word, vec![word]);
        let (before, round, after) = (air.add_block(), air.add_block(), air.add_block());
        air.terminate(before, Term::Br(round));
        let (zero, one) = (air.c_i32(0), air.c_i32(1));
        let counters = [0, 1].map(|_| air.emit(round, word, Op::Phi(vec![(zero, before)])));
        let next = counters.map(|counter| air.emit(round, word, Op::Bin { op: BinOp::Add, a: counter, b: one, fast_math: 0 }));
        for which in [0, 1] {
            let V::Inst(counter) = counters[which] else { panic!() };
            let Op::Phi(comes) = &mut air.inst_mut(counter).op else { panic!() };
            comes.push((next[which], round));
        }
        let goes_on = air.emit(round, truth, Op::Cmp { pred: 36, a: next[0], b: V::Arg(0) });
        air.terminate(round, Term::CondBr(goes_on, round, after));
        air.terminate(after, Term::RetVal(next[1]));
        air
    }

    #[test]
    fn the_option_reaches_a_program_with_a_result_through_the_passes_of_every_program() {
        let mut air = program_with_a_result();
        {
            let _on = crate::emit::air::OneCounterScope::new(true);
            crate::emit::air::opt::optimise(&mut air, 0);
        }
        assert_eq!(air.blocks[1].phis.len(), 1);
        let mut without = program_with_a_result();
        crate::emit::air::opt::optimise(&mut without, 0);
        assert_eq!(without.blocks[1].phis.len(), 2, "without the option both counters stay");
    }

    #[test]
    fn counters_that_start_or_step_apart_stay_two() {
        for (starts, steps) in [([0, 1], [1, 1]), ([0, 0], [1, 2])] {
            let (mut air, ..) = program(starts, steps);
            assert!(!count_once(&mut air));
            assert_eq!(air.blocks[1].phis.len(), 2);
        }
    }
}
