//! What Apple's linker takes out of a library, done here so every program has it without the tool
//! (`emit::Options::folds`): whole numbers reckoned from constants, steps that change nothing,
//! branches on a constant, blocks nothing leads to, a block joined to the only one that leads to
//! it, empty blocks passed over, and a choice between real numbers kept as a real number where
//! the lowering carried it as the 32 bits of a console register. Whole numbers, the same bits
//! under another type, and the shape of the program only: no float is reckoned, so the results
//! are the same bits.
use super::bitcode::{AirModule, BinOp, CastOp, Const, Op, Term, Ty, TypeDef, V};
use super::opt::{apply_repl, fold_const_cast, for_each_op_val, map_op_vals};

const MOST_ROUNDS: usize = 8;

const EQUAL: u8 = 32;
const NOT_EQUAL: u8 = 33;
const ABOVE: u8 = 34;
const ABOVE_OR_EQUAL: u8 = 35;
const BELOW: u8 = 36;
const BELOW_OR_EQUAL: u8 = 37;
const GREATER: u8 = 38;
const GREATER_OR_EQUAL: u8 = 39;
const LESS: u8 = 40;
const LESS_OR_EQUAL: u8 = 41;

/// Whether anything changed. What is left unread is for the caller to take away.
pub(super) fn fold(air: &mut AirModule) -> bool {
    let mut any = false;
    for _ in 0..MOST_ROUNDS {
        // First, so that no block left behind still reads a choice under its old type.
        let mut changed = drop_what_nothing_leads_to(air);
        changed |= settle_the_values(air);
        changed |= keep_the_reals_real(air);
        changed |= settle_the_branches(air);
        changed |= drop_what_nothing_leads_to(air);
        changed |= join_the_blocks(air);
        changed |= pass_over_the_empty_blocks(air);
        if !changed {
            break;
        }
        any = true;
    }
    any
}

/// The instructions and block ends of the blocks something leads to.
pub(super) fn instruction_count(air: &AirModule) -> usize {
    let reached = reached(air);
    air.blocks.iter().zip(reached).filter(|(_, reached)| *reached).map(|(block, _)| block.phis.len() + block.body.len() + 1).sum()
}

fn ways_out(term: Option<Term>) -> Vec<usize> {
    match term {
        Some(Term::Br(to)) => vec![to],
        Some(Term::CondBr(_, yes, no)) if yes == no => vec![yes],
        Some(Term::CondBr(_, yes, no)) => vec![yes, no],
        _ => Vec::new(),
    }
}

fn reached(air: &AirModule) -> Vec<bool> {
    let mut reached = vec![false; air.blocks.len()];
    if air.blocks.is_empty() {
        return reached;
    }
    let mut waiting = vec![0];
    reached[0] = true;
    while let Some(block) = waiting.pop() {
        for to in ways_out(air.blocks[block].term) {
            if !reached[to] {
                reached[to] = true;
                waiting.push(to);
            }
        }
    }
    reached
}

/// For every block the blocks that lead to it, among those something leads to.
fn ways_in(air: &AirModule) -> Vec<Vec<usize>> {
    let reached = reached(air);
    let mut ways_in = vec![Vec::new(); air.blocks.len()];
    for (block, _) in reached.iter().enumerate().filter(|(_, reached)| **reached) {
        for to in ways_out(air.blocks[block].term) {
            ways_in[to].push(block);
        }
    }
    ways_in
}

fn settled(replaced: &[Option<V>], mut value: V) -> V {
    while let V::Inst(id) = value {
        match replaced[id as usize] {
            Some(by) => value = by,
            None => break,
        }
    }
    value
}

fn settle_the_values(air: &mut AirModule) -> bool {
    let reached = reached(air);
    let mut replaced: Vec<Option<V>> = vec![None; air.insts_len()];
    let mut changed = false;
    for block in 0..air.blocks.len() {
        if !reached[block] {
            continue;
        }
        let ids: Vec<u32> = air.blocks[block].phis.iter().chain(&air.blocks[block].body).copied().collect();
        for id in ids {
            map_op_vals(&mut air.inst_mut(id).op, |value| settled(&replaced, value));
            if let Some(simpler) = simpler(air, id) {
                replaced[id as usize] = Some(simpler);
                changed = true;
            }
        }
    }
    if changed {
        apply_repl(air, &replaced);
    }
    changed
}

/// A `select` or `phi` of 32 bits that is only ever read as a real number, and chooses between
/// real numbers carried as bits, constants and other such choices, becomes one of real numbers:
/// the casts into it and out of it go. The bits it gives are the same.
fn keep_the_reals_real(air: &mut AirModule) -> bool {
    let (word, real) = (air.i32(), air.f32());
    let reached = reached(air);
    let count = air.insts_len();
    let mut is_a_choice = vec![false; count];
    let mut readers: Vec<Vec<u32>> = vec![Vec::new(); count];
    let mut ids = Vec::new();
    for block in (0..air.blocks.len()).filter(|&block| reached[block]) {
        for &id in air.blocks[block].phis.iter().chain(&air.blocks[block].body) {
            ids.push(id);
            is_a_choice[id as usize] = air.inst(id).ty == word && matches!(air.inst(id).op, Op::Select { .. } | Op::Phi(_));
            for_each_op_val(&air.inst(id).op, |value| {
                if let V::Inst(read) = value {
                    readers[read as usize].push(id);
                }
            });
        }
        if let Some(Term::CondBr(V::Inst(read), ..) | Term::RetVal(V::Inst(read))) = air.blocks[block].term {
            readers[read as usize].push(u32::MAX);
        }
    }
    let chosen_of = |air: &AirModule, id: u32| -> Vec<V> {
        match &air.inst(id).op {
            Op::Select { t, f, .. } => vec![*t, *f],
            Op::Phi(comes) => comes.iter().map(|&(value, _)| value).collect(),
            _ => Vec::new(),
        }
    };
    let real_under = |air: &AirModule, value: V| -> Option<V> {
        let V::Inst(id) = value else { return None };
        match air.inst(id).op {
            Op::Cast { op: CastOp::Bitcast, v } if air.value_ty(v) == Some(real) => Some(v),
            _ => None,
        }
    };
    loop {
        let mut fewer = false;
        for &id in &ids {
            if !is_a_choice[id as usize] {
                continue;
            }
            let reads_fit = readers[id as usize].iter().all(|&reader| {
                reader != u32::MAX
                    && (is_a_choice[reader as usize]
                        || (air.inst(reader).ty == real && matches!(air.inst(reader).op, Op::Cast { op: CastOp::Bitcast, .. })))
            });
            let chosen_fit = chosen_of(air, id).into_iter().all(|value| match value {
                V::Const(_) => matches!(air.const_of(value), Some(Const::Int(_) | Const::Undef | Const::Zero)),
                V::Inst(chosen) => is_a_choice[chosen as usize] || real_under(air, value).is_some(),
                _ => false,
            });
            if !(reads_fit && chosen_fit) {
                is_a_choice[id as usize] = false;
                fewer = true;
            }
        }
        if !fewer {
            break;
        }
    }
    let choices: Vec<u32> = ids.iter().copied().filter(|&id| is_a_choice[id as usize]).collect();
    if choices.is_empty() {
        return false;
    }
    let mut replaced: Vec<Option<V>> = vec![None; count];
    for &id in &choices {
        let mut as_real: Vec<(V, V)> = Vec::new();
        for value in chosen_of(air, id) {
            let becomes = match value {
                V::Const(_) => match air.const_of(value).cloned() {
                    Some(Const::Int(bits)) => air.c_f32(bits as u32),
                    Some(Const::Undef) => air.c_undef(real),
                    _ => air.c_zero(real),
                },
                _ => real_under(air, value).unwrap_or(value),
            };
            as_real.push((value, becomes));
        }
        let inst = air.inst_mut(id);
        inst.ty = real;
        let becomes = |value: V| as_real.iter().find(|(was, _)| *was == value).map_or(value, |&(_, becomes)| becomes);
        match &mut inst.op {
            Op::Select { t, f, .. } => {
                *t = becomes(*t);
                *f = becomes(*f);
            }
            Op::Phi(comes) => {
                for (value, _) in comes.iter_mut() {
                    *value = becomes(*value);
                }
            }
            _ => {}
        }
        for &reader in &readers[id as usize] {
            if !is_a_choice[reader as usize] {
                replaced[reader as usize] = Some(V::Inst(id));
            }
        }
    }
    apply_repl(air, &replaced);
    true
}

/// The value an instruction always has, where that is plain from the instruction alone.
fn simpler(air: &mut AirModule, id: u32) -> Option<V> {
    let ty = air.inst(id).ty;
    match air.inst(id).op.clone() {
        Op::Phi(comes) => {
            let mut others = comes.iter().map(|&(value, _)| value).filter(|&value| value != V::Inst(id));
            let first = others.next()?;
            others.all(|value| value == first).then_some(first)
        }
        Op::Bin { op, a, b, .. } => whole_number(air, ty, op, a, b),
        Op::Cmp { pred, a, b } => compared(air, pred, a, b),
        Op::Select { cond, t, f } => {
            if t == f {
                return Some(t);
            }
            let is_one_bit = matches!(air.value_ty(cond).map(|ty| air.type_def(ty).clone()), Some(TypeDef::Int(1)));
            let chosen = air.const_int(cond).filter(|_| is_one_bit)?;
            Some(if chosen & 1 == 1 { t } else { f })
        }
        Op::Cast { op: op @ (CastOp::ZExt | CastOp::SExt | CastOp::Trunc | CastOp::Bitcast), v: v @ V::Const(_) } => fold_const_cast(air, op, v, ty),
        Op::Cast { op: CastOp::IntToPtr, v } if air.const_int(v) == Some(0) && matches!(air.type_def(ty), TypeDef::Ptr(..)) => Some(air.c_zero(ty)),
        Op::Cast { op: CastOp::Bitcast, v } => {
            if air.value_ty(v) == Some(ty) {
                return Some(v);
            }
            let V::Inst(inner) = v else { return None };
            match air.inst(inner).op {
                Op::Cast { op: CastOp::Bitcast, v: first } if air.value_ty(first) == Some(ty) => Some(first),
                _ => None,
            }
        }
        _ => None,
    }
}

fn bits_of(air: &AirModule, ty: Ty) -> Option<u32> {
    match air.type_def(ty) {
        TypeDef::Int(bits) if (1..=64).contains(bits) => Some(*bits),
        _ => None,
    }
}

fn all_ones(bits: u32) -> u64 {
    if bits == 64 { u64::MAX } else { (1u64 << bits) - 1 }
}

/// The constant of `bits` bits, written the way the lowering writes its own.
fn number(air: &mut AirModule, ty: Ty, bits: u32, value: u64) -> V {
    let value = value & all_ones(bits);
    if bits == 1 {
        return air.c_i1(value == 1);
    }
    let shift = 64 - bits;
    air.const_val(ty, Const::Int(((value << shift) as i64) >> shift))
}

fn as_signed(bits: u32, value: u64) -> i64 {
    let shift = 64 - bits;
    ((value << shift) as i64) >> shift
}

/// A signed division with a result: not by nothing, and not the least number by minus one.
fn divides(bits: u32, left: u64, right: u64) -> bool {
    right != 0 && !(left == 1u64 << (bits - 1) && right == all_ones(bits))
}

fn whole_number(air: &mut AirModule, ty: Ty, op: BinOp, a: V, b: V) -> Option<V> {
    let bits = bits_of(air, ty)?;
    let ones = all_ones(bits);
    let known = |air: &AirModule, value: V| air.const_int(value).map(|number| number as u64 & ones);
    let (left, right) = (known(air, a), known(air, b));
    if let (Some(left), Some(right)) = (left, right) {
        let reckoned = match op {
            BinOp::Add => left.wrapping_add(right),
            BinOp::Sub => left.wrapping_sub(right),
            BinOp::Mul => left.wrapping_mul(right),
            BinOp::And => left & right,
            BinOp::Or => left | right,
            BinOp::Xor => left ^ right,
            BinOp::Shl if right < u64::from(bits) => left << right,
            BinOp::LShr if right < u64::from(bits) => left >> right,
            BinOp::AShr if right < u64::from(bits) => (as_signed(bits, left) >> right) as u64,
            BinOp::UDiv if right != 0 => left / right,
            BinOp::URem if right != 0 => left % right,
            BinOp::SDiv if divides(bits, left, right) => as_signed(bits, left).wrapping_div(as_signed(bits, right)) as u64,
            BinOp::SRem if divides(bits, left, right) => as_signed(bits, left).wrapping_rem(as_signed(bits, right)) as u64,
            _ => return None,
        };
        return Some(number(air, ty, bits, reckoned));
    }
    let nothing = |air: &mut AirModule| Some(number(air, ty, bits, 0));
    match (op, left, right) {
        (BinOp::Add | BinOp::Or | BinOp::Xor, Some(0), _) => Some(b),
        (BinOp::Add | BinOp::Sub | BinOp::Or | BinOp::Xor | BinOp::Shl | BinOp::LShr | BinOp::AShr, _, Some(0)) => Some(a),
        (BinOp::Mul | BinOp::And, Some(0), _) | (BinOp::Mul | BinOp::And, _, Some(0)) => nothing(air),
        (BinOp::Mul, Some(1), _) => Some(b),
        (BinOp::Mul | BinOp::UDiv, _, Some(1)) => Some(a),
        (BinOp::And, Some(left), _) if left == ones => Some(b),
        (BinOp::And, _, Some(right)) if right == ones => Some(a),
        (BinOp::Sub | BinOp::Xor, None, None) if a == b => nothing(air),
        (BinOp::And | BinOp::Or, None, None) if a == b => Some(a),
        _ => None,
    }
}

fn compared(air: &mut AirModule, pred: u8, a: V, b: V) -> Option<V> {
    if !(EQUAL..=LESS_OR_EQUAL).contains(&pred) {
        return None;
    }
    let bits = bits_of(air, air.value_ty(a)?)?;
    if a == b {
        return Some(air.c_i1(matches!(pred, EQUAL | ABOVE_OR_EQUAL | BELOW_OR_EQUAL | GREATER_OR_EQUAL | LESS_OR_EQUAL)));
    }
    let ones = all_ones(bits);
    let (left, right) = (air.const_int(a)? as u64 & ones, air.const_int(b)? as u64 & ones);
    let (signed_left, signed_right) = (as_signed(bits, left), as_signed(bits, right));
    let holds = match pred {
        EQUAL => left == right,
        NOT_EQUAL => left != right,
        ABOVE => left > right,
        ABOVE_OR_EQUAL => left >= right,
        BELOW => left < right,
        BELOW_OR_EQUAL => left <= right,
        GREATER => signed_left > signed_right,
        GREATER_OR_EQUAL => signed_left >= signed_right,
        LESS => signed_left < signed_right,
        _ => signed_left <= signed_right,
    };
    Some(air.c_i1(holds))
}

/// `block` no longer comes from `from`.
fn forget_the_way(air: &mut AirModule, from: usize, block: usize) {
    for phi in air.blocks[block].phis.clone() {
        if let Op::Phi(comes) = &mut air.inst_mut(phi).op {
            comes.retain(|&(_, way)| way != from);
        }
    }
}

/// A branch on a constant, or to one place either way, goes there.
fn settle_the_branches(air: &mut AirModule) -> bool {
    let reached = reached(air);
    let mut changed = false;
    for block in 0..air.blocks.len() {
        let Some(Term::CondBr(test, yes, no)) = air.blocks[block].term else { continue };
        if !reached[block] {
            continue;
        }
        if yes == no {
            air.blocks[block].term = Some(Term::Br(yes));
            for phi in air.blocks[yes].phis.clone() {
                if let Op::Phi(comes) = &mut air.inst_mut(phi).op {
                    let mut seen = false;
                    comes.retain(|&(_, way)| way != block || !std::mem::replace(&mut seen, true));
                }
            }
            changed = true;
            continue;
        }
        let is_one_bit = matches!(air.value_ty(test).map(|ty| air.type_def(ty).clone()), Some(TypeDef::Int(1)));
        let Some(known) = air.const_int(test).filter(|_| is_one_bit) else { continue };
        let (taken, left) = if known & 1 == 1 { (yes, no) } else { (no, yes) };
        air.blocks[block].term = Some(Term::Br(taken));
        forget_the_way(air, block, left);
        changed = true;
    }
    changed
}

fn drop_what_nothing_leads_to(air: &mut AirModule) -> bool {
    let reached = reached(air);
    if reached.iter().all(|reached| *reached) {
        return false;
    }
    for block in 0..air.blocks.len() {
        if !reached[block] {
            continue;
        }
        for phi in air.blocks[block].phis.clone() {
            if let Op::Phi(comes) = &mut air.inst_mut(phi).op {
                comes.retain(|&(_, way)| reached[way]);
            }
        }
    }
    air.keep_blocks(&reached);
    true
}

/// A block whose only way in is the plain end of one other block becomes the end of that block.
fn join_the_blocks(air: &mut AirModule) -> bool {
    let mut ways_in = ways_in(air);
    let reached = reached(air);
    let mut kept = vec![true; air.blocks.len()];
    let mut replaced: Vec<Option<V>> = vec![None; air.insts_len()];
    let mut changed = false;
    for first in 0..air.blocks.len() {
        if !reached[first] || !kept[first] {
            continue;
        }
        while let Some(Term::Br(second)) = air.blocks[first].term {
            if second == 0 || second == first || ways_in[second] != [first] {
                break;
            }
            let phis = air.blocks[second].phis.clone();
            let come_one_way = phis.iter().all(|&phi| matches!(&air.inst(phi).op, Op::Phi(comes) if comes.len() == 1 && comes[0].1 == first));
            if !come_one_way {
                break;
            }
            for phi in phis {
                if let Op::Phi(comes) = &air.inst(phi).op {
                    replaced[phi as usize] = Some(comes[0].0);
                }
            }
            let joined = std::mem::take(&mut air.blocks[second]);
            air.blocks[first].body.extend(joined.body);
            air.blocks[first].term = joined.term;
            for after in ways_out(joined.term) {
                for way in ways_in[after].iter_mut().filter(|way| **way == second) {
                    *way = first;
                }
                for phi in air.blocks[after].phis.clone() {
                    if let Op::Phi(comes) = &mut air.inst_mut(phi).op {
                        for (_, way) in comes.iter_mut().filter(|(_, way)| *way == second) {
                            *way = first;
                        }
                    }
                }
            }
            kept[second] = false;
            changed = true;
        }
    }
    if changed {
        apply_repl(air, &replaced);
        air.keep_blocks(&kept);
    }
    changed
}

/// A block that holds nothing and only leads on is left out: what led to it leads on itself.
/// Not where one of those leads there already, since a block may come from another one way only.
fn pass_over_the_empty_blocks(air: &mut AirModule) -> bool {
    let mut kept = vec![true; air.blocks.len()];
    let mut changed = false;
    loop {
        let ways_in = ways_in(air);
        let reached = reached(air);
        let empty = (1..air.blocks.len()).find_map(|block| {
            let Some(Term::Br(on)) = air.blocks[block].term else { return None };
            let holds_nothing = air.blocks[block].phis.is_empty() && air.blocks[block].body.is_empty();
            let is_free = reached[block] && kept[block] && holds_nothing && on != block && !ways_in[block].is_empty();
            (is_free && ways_in[block].iter().all(|way| !ways_in[on].contains(way))).then_some((block, on))
        });
        let Some((block, on)) = empty else { break };
        for &way in &ways_in[block] {
            air.blocks[way].term = air.blocks[way].term.map(|term| match term {
                Term::Br(_) => Term::Br(on),
                Term::CondBr(test, yes, no) => Term::CondBr(test, if yes == block { on } else { yes }, if no == block { on } else { no }),
                other => other,
            });
        }
        for phi in air.blocks[on].phis.clone() {
            if let Op::Phi(comes) = &mut air.inst_mut(phi).op {
                let Some(at) = comes.iter().position(|&(_, way)| way == block) else { continue };
                let (value, _) = comes.remove(at);
                comes.extend(ways_in[block].iter().map(|&way| (value, way)));
            }
        }
        air.blocks[block].term = None;
        kept[block] = false;
        changed = true;
    }
    if changed {
        air.keep_blocks(&kept);
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(blocks: usize) -> (AirModule, Vec<usize>) {
        let mut air = AirModule::new();
        let word = air.i32();
        air.define_entry_with_ret("main", word, vec![word, word]);
        let blocks = (0..blocks).map(|_| air.add_block()).collect();
        (air, blocks)
    }

    fn result(air: &AirModule, block: usize) -> V {
        let Some(Term::RetVal(result)) = air.blocks[block].term else { panic!("no result") };
        result
    }

    #[test]
    fn whole_numbers_of_constants_are_reckoned_on_their_own_bits() {
        let (mut air, _) = program(1);
        let word = air.i32();
        for (op, left, right, wanted) in [
            (BinOp::Mul, 0, 64, 0),
            (BinOp::Add, -1, 1, 0),
            (BinOp::Sub, 0, 1, -1),
            (BinOp::Mul, 0x10000, 0x10000, 0),
            (BinOp::LShr, -1, 28, 15),
            (BinOp::AShr, -16, 2, -4),
            (BinOp::Shl, 1, 31, i32::MIN),
            (BinOp::UDiv, -2, 2, 0x7fff_ffff),
            (BinOp::SDiv, -6, 2, -3),
            (BinOp::URem, 7, 4, 3),
            (BinOp::Xor, 5, 3, 6),
        ] {
            let (left, right, wanted) = (air.c_i32(left), air.c_i32(right), air.c_i32(wanted));
            assert_eq!(whole_number(&mut air, word, op, left, right), Some(wanted), "{op:?}");
        }
        let (one, none, wide) = (air.c_i32(1), air.c_i32(0), air.c_i32(32));
        assert_eq!(whole_number(&mut air, word, BinOp::UDiv, one, none), None);
        assert_eq!(whole_number(&mut air, word, BinOp::SRem, one, none), None);
        assert_eq!(whole_number(&mut air, word, BinOp::Shl, one, wide), None);
    }

    #[test]
    fn a_step_that_changes_nothing_gives_what_it_had() {
        let (mut air, _) = program(1);
        let word = air.i32();
        let (given, other) = (V::Arg(0), V::Arg(1));
        let (none, one, ones) = (air.c_i32(0), air.c_i32(1), air.c_i32(-1));
        assert_eq!(whole_number(&mut air, word, BinOp::Add, given, none), Some(given));
        assert_eq!(whole_number(&mut air, word, BinOp::Add, none, given), Some(given));
        assert_eq!(whole_number(&mut air, word, BinOp::Sub, given, none), Some(given));
        assert_eq!(whole_number(&mut air, word, BinOp::Sub, none, given), None);
        assert_eq!(whole_number(&mut air, word, BinOp::Mul, given, one), Some(given));
        assert_eq!(whole_number(&mut air, word, BinOp::Mul, none, given), Some(none));
        assert_eq!(whole_number(&mut air, word, BinOp::And, given, ones), Some(given));
        assert_eq!(whole_number(&mut air, word, BinOp::And, given, none), Some(none));
        assert_eq!(whole_number(&mut air, word, BinOp::LShr, given, none), Some(given));
        assert_eq!(whole_number(&mut air, word, BinOp::Xor, given, given), Some(none));
        assert_eq!(whole_number(&mut air, word, BinOp::Or, given, given), Some(given));
        assert_eq!(whole_number(&mut air, word, BinOp::Add, given, other), None);
        assert_eq!(whole_number(&mut air, word, BinOp::Mul, given, ones), None);
    }

    #[test]
    fn a_comparison_of_constants_or_of_a_value_with_itself_is_known() {
        let (mut air, _) = program(1);
        let (yes, no) = (air.c_i1(true), air.c_i1(false));
        let (minus, two) = (air.c_i32(-1), air.c_i32(2));
        assert_eq!(compared(&mut air, ABOVE, minus, two), Some(yes));
        assert_eq!(compared(&mut air, GREATER, minus, two), Some(no));
        assert_eq!(compared(&mut air, BELOW_OR_EQUAL, two, two), Some(yes));
        assert_eq!(compared(&mut air, NOT_EQUAL, V::Arg(0), V::Arg(0)), Some(no));
        assert_eq!(compared(&mut air, EQUAL, V::Arg(0), V::Arg(1)), None);
        let (half, whole) = (air.c_f32(0.5f32.to_bits()), air.c_f32(1f32.to_bits()));
        assert_eq!(compared(&mut air, 1, half, whole), None, "floats are left alone");
        assert_eq!(compared(&mut air, EQUAL, half, half), None, "floats are left alone");
    }

    #[test]
    fn a_branch_on_a_constant_leaves_one_way_and_the_other_block_goes() {
        let (mut air, blocks) = program(4);
        let (word, truth) = (air.i32(), air.i1());
        let [first, taken, left, end] = blocks[..] else { panic!() };
        let (two, three) = (air.c_i32(2), air.c_i32(3));
        let test = air.emit(first, truth, Op::Cmp { pred: BELOW, a: two, b: three });
        air.terminate(first, Term::CondBr(test, taken, left));
        let doubled = air.emit(taken, word, Op::Bin { op: BinOp::Add, a: V::Arg(0), b: V::Arg(0), fast_math: 0 });
        air.terminate(taken, Term::Br(end));
        let other = air.emit(left, word, Op::Bin { op: BinOp::Mul, a: V::Arg(0), b: V::Arg(1), fast_math: 0 });
        air.terminate(left, Term::Br(end));
        let met = air.emit(end, word, Op::Phi(vec![(doubled, taken), (other, left)]));
        air.terminate(end, Term::RetVal(met));
        assert!(fold(&mut air));
        assert_eq!(air.blocks.len(), 1, "one block is left");
        assert_eq!(result(&air, 0), doubled);
        assert_eq!(air.blocks[0].body, [match doubled {
            V::Inst(id) => id,
            _ => panic!(),
        }]);
    }

    #[test]
    fn a_loop_keeps_its_blocks_and_its_values() {
        let (mut air, blocks) = program(4);
        let (word, truth) = (air.i32(), air.i1());
        let [before, round, step, after] = blocks[..] else { panic!() };
        air.terminate(before, Term::Br(round));
        let (none, one) = (air.c_i32(0), air.c_i32(1));
        let counter = air.emit(round, word, Op::Phi(vec![(none, before)]));
        let goes_on = air.emit(round, truth, Op::Cmp { pred: BELOW, a: counter, b: V::Arg(0) });
        air.terminate(round, Term::CondBr(goes_on, step, after));
        let next = air.emit(step, word, Op::Bin { op: BinOp::Add, a: counter, b: one, fast_math: 0 });
        air.terminate(step, Term::Br(round));
        air.set_phi_incoming(counter, vec![(none, before), (next, step)]);
        air.terminate(after, Term::RetVal(counter));
        let count = instruction_count(&air);
        fold(&mut air);
        assert_eq!(air.blocks.len(), 4);
        assert_eq!(instruction_count(&air), count);
        let V::Inst(counter) = counter else { panic!() };
        assert!(matches!(&air.inst(counter).op, Op::Phi(comes) if comes.len() == 2));
    }

    #[test]
    fn an_empty_block_is_passed_over_and_the_value_comes_from_what_led_to_it() {
        let (mut air, blocks) = program(5);
        let (word, truth) = (air.i32(), air.i1());
        let [first, work, empty, other, end] = blocks[..] else { panic!() };
        let test = air.emit(first, truth, Op::Cmp { pred: BELOW, a: V::Arg(0), b: V::Arg(1) });
        air.terminate(first, Term::CondBr(test, work, other));
        let doubled = air.emit(work, word, Op::Bin { op: BinOp::Add, a: V::Arg(0), b: V::Arg(0), fast_math: 0 });
        air.terminate(work, Term::CondBr(test, empty, other));
        air.terminate(empty, Term::Br(end));
        let product = air.emit(other, word, Op::Bin { op: BinOp::Mul, a: V::Arg(0), b: V::Arg(1), fast_math: 0 });
        air.terminate(other, Term::Br(end));
        let met = air.emit(end, word, Op::Phi(vec![(doubled, empty), (product, other)]));
        air.terminate(end, Term::RetVal(met));
        assert!(fold(&mut air));
        assert_eq!(air.blocks.len(), 4);
        let V::Inst(met) = met else { panic!() };
        let Op::Phi(comes) = &air.inst(met).op else { panic!() };
        assert_eq!(comes.len(), 2);
        assert!(comes.contains(&(doubled, 1)), "the value now comes from the block that worked: {comes:?}");
        assert!(matches!(air.blocks[1].term, Some(Term::CondBr(_, 3, 2))), "{:?}", air.blocks[1].term);
    }

    #[test]
    fn an_empty_block_stays_where_its_way_in_leads_on_already() {
        let (mut air, blocks) = program(3);
        let (word, truth) = (air.i32(), air.i1());
        let [first, empty, end] = blocks[..] else { panic!() };
        let test = air.emit(first, truth, Op::Cmp { pred: BELOW, a: V::Arg(0), b: V::Arg(1) });
        air.terminate(first, Term::CondBr(test, empty, end));
        air.terminate(empty, Term::Br(end));
        let met = air.emit(end, word, Op::Phi(vec![(V::Arg(0), empty), (V::Arg(1), first)]));
        air.terminate(end, Term::RetVal(met));
        assert!(!fold(&mut air));
        assert_eq!(air.blocks.len(), 3);
    }

    #[test]
    fn casts_there_and_back_and_a_choice_already_made_give_the_first_value() {
        let (mut air, blocks) = program(1);
        let (word, real) = (air.i32(), air.f32());
        let as_real = air.emit(blocks[0], real, Op::Cast { op: CastOp::Bitcast, v: V::Arg(0) });
        let back = air.emit(blocks[0], word, Op::Cast { op: CastOp::Bitcast, v: as_real });
        let always = air.c_i1(true);
        let chosen = air.emit(blocks[0], word, Op::Select { cond: always, t: back, f: V::Arg(1) });
        air.terminate(blocks[0], Term::RetVal(chosen));
        assert!(fold(&mut air));
        assert_eq!(result(&air, 0), V::Arg(0));
    }

    #[test]
    fn the_address_nothing_is_a_constant() {
        let (mut air, blocks) = program(1);
        let word = air.i32();
        let address = air.ptr(word, 1);
        let nowhere = air.c_i64(0);
        let nothing = air.emit(blocks[0], address, Op::Cast { op: CastOp::IntToPtr, v: nowhere });
        let somewhere = air.c_i64(64);
        let something = air.emit(blocks[0], address, Op::Cast { op: CastOp::IntToPtr, v: somewhere });
        let (V::Inst(nothing), V::Inst(something)) = (nothing, something) else { panic!() };
        let null = air.c_zero(address);
        assert_eq!(simpler(&mut air, nothing), Some(null));
        assert_eq!(simpler(&mut air, something), None);
    }

    #[test]
    fn a_choice_between_reals_carried_as_bits_becomes_a_choice_between_reals() {
        let (mut air, blocks) = program(1);
        let (word, real, truth) = (air.i32(), air.f32(), air.i1());
        let block = blocks[0];
        let given = air.emit(block, real, Op::Cast { op: CastOp::UiToFp, v: V::Arg(0) });
        let as_bits = air.emit(block, word, Op::Cast { op: CastOp::Bitcast, v: given });
        let test = air.emit(block, truth, Op::Cmp { pred: BELOW, a: V::Arg(0), b: V::Arg(1) });
        let one = air.c_i32(1f32.to_bits() as i32);
        let chosen = air.emit(block, word, Op::Select { cond: test, t: as_bits, f: one });
        let read = air.emit(block, real, Op::Cast { op: CastOp::Bitcast, v: chosen });
        let whole = air.emit(block, word, Op::Cast { op: CastOp::FpToUi, v: read });
        air.terminate(block, Term::RetVal(whole));
        assert!(fold(&mut air));
        let V::Inst(chosen_id) = chosen else { panic!() };
        assert_eq!(air.inst(chosen_id).ty, real);
        let one_real = air.c_f32(1f32.to_bits());
        assert!(matches!(air.inst(chosen_id).op, Op::Select { t, f, .. } if t == given && f == one_real));
        let V::Inst(whole) = whole else { panic!() };
        assert!(matches!(air.inst(whole).op, Op::Cast { v, .. } if v == chosen));
    }

    #[test]
    fn a_choice_read_as_a_whole_number_too_stays_one_of_bits() {
        let (mut air, blocks) = program(1);
        let (word, real, truth) = (air.i32(), air.f32(), air.i1());
        let block = blocks[0];
        let given = air.emit(block, real, Op::Cast { op: CastOp::UiToFp, v: V::Arg(0) });
        let as_bits = air.emit(block, word, Op::Cast { op: CastOp::Bitcast, v: given });
        let test = air.emit(block, truth, Op::Cmp { pred: BELOW, a: V::Arg(0), b: V::Arg(1) });
        let chosen = air.emit(block, word, Op::Select { cond: test, t: as_bits, f: V::Arg(1) });
        let read = air.emit(block, real, Op::Cast { op: CastOp::Bitcast, v: chosen });
        let whole = air.emit(block, word, Op::Cast { op: CastOp::FpToUi, v: read });
        let sum = air.emit(block, word, Op::Bin { op: BinOp::Add, a: whole, b: chosen, fast_math: 0 });
        air.terminate(block, Term::RetVal(sum));
        assert!(!fold(&mut air));
        let V::Inst(chosen) = chosen else { panic!() };
        assert_eq!(air.inst(chosen).ty, word);
    }

    #[test]
    fn the_option_reaches_every_program_through_the_common_passes_and_is_off_without_it() {
        let build = || {
            let (mut air, blocks) = program(2);
            let word = air.i32();
            let (none, wide) = (air.c_i32(0), air.c_i32(64));
            let product = air.emit(blocks[0], word, Op::Bin { op: BinOp::Mul, a: none, b: wide, fast_math: 0 });
            let sum = air.emit(blocks[0], word, Op::Bin { op: BinOp::Add, a: product, b: V::Arg(0), fast_math: 0 });
            air.terminate(blocks[0], Term::Br(blocks[1]));
            air.terminate(blocks[1], Term::RetVal(sum));
            air
        };
        let mut with = build();
        {
            let _on = crate::emit::air::FoldsScope::new(true);
            crate::emit::air::opt::optimise(&mut with, 0);
        }
        assert_eq!(with.blocks.len(), 1);
        assert_eq!(result(&with, 0), V::Arg(0));
        let mut without = build();
        crate::emit::air::opt::optimise(&mut without, 0);
        assert_eq!(without.blocks.len(), 2);
        assert!(matches!(result(&without, 1), V::Inst(_)));
    }
}
