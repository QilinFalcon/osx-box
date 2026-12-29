//! Work whose result does not count is passed over.
//!
//! A program looks up the shadow of a light and then multiplies it with what the light gives, which
//! is often nothing; or it works something out and then uses it only where another question is
//! answered with yes. Where that is known before the work begins, the branch in front of the work
//! asks for it as well.

use std::collections::{HashMap, HashSet};

use super::bitcode::{AirModule, BinOp, Op, Term, TypeDef, V};
use super::opt::{AirDom, for_each_op_val, is_sinkable};
use super::reads::can_wait;

/// Equal, as an ordered comparison of floats is numbered.
const SAME: u8 = 1;

/// The most questions one branch asks more, and the most sums made earlier for them.
const MOST_QUESTIONS: usize = 4;
const MOST_SUMS: usize = 12;
const DEEPEST: u32 = 24;

/// As many reads of buffers are worth a question; one read of a texture is, and so is a loop.
const WORTH_A_QUESTION: u32 = 3;

#[derive(Clone, PartialEq, Debug)]
enum Test {
    IsZero(V),
    Is(V, bool),
    Any(Vec<Test>),
    All(Vec<Test>),
}

impl Test {
    fn any(tests: Vec<Test>) -> Option<Test> {
        let mut left = Vec::new();
        for test in tests {
            match test {
                Test::Any(inner) => inner.into_iter().for_each(|test| add(&mut left, test)),
                test => add(&mut left, test),
            }
        }
        if left.len() > 1 { Some(Test::Any(left)) } else { left.pop() }
    }

    /// Nothing for no tests, and for those that are never met together.
    fn all(tests: Vec<Test>) -> Option<Test> {
        let mut left = Vec::new();
        for test in tests {
            match test {
                Test::All(inner) => inner.into_iter().for_each(|test| add(&mut left, test)),
                test => add(&mut left, test),
            }
        }
        let is_denied = |test: &Test| matches!(test, Test::Is(value, on) if left.contains(&Test::Is(*value, !on)));
        if left.iter().any(is_denied) {
            return None;
        }
        if left.len() > 1 { Some(Test::All(left)) } else { left.pop() }
    }

    fn values(&self, out: &mut Vec<V>) {
        match self {
            Test::IsZero(value) | Test::Is(value, _) => {
                if !out.contains(value) {
                    out.push(*value);
                }
            }
            Test::Any(tests) | Test::All(tests) => tests.iter().for_each(|test| test.values(out)),
        }
    }
}

fn add(tests: &mut Vec<Test>, test: Test) {
    if !tests.contains(&test) {
        tests.push(test);
    }
}

enum User {
    Inst(u32),
    /// A value of a phi, and the block it comes from.
    Phi(u32, usize),
    End,
}

struct Program<'a> {
    air: &'a AirModule,
    dom: &'a AirDom,
    home: Vec<usize>,
    users: Vec<Vec<(User, usize)>>,
}

impl<'a> Program<'a> {
    fn of(air: &'a AirModule, dom: &'a AirDom) -> Self {
        let mut home = vec![usize::MAX; air.insts_len()];
        let mut users: Vec<Vec<(User, usize)>> = Vec::new();
        users.resize_with(air.insts_len(), Vec::new);
        for &block in dom.order() {
            for &phi in &air.blocks[block].phis {
                home[phi as usize] = block;
                let Op::Phi(ways) = &air.inst(phi).op else { continue };
                for &(value, from) in ways {
                    if let V::Inst(value) = value {
                        users[value as usize].push((User::Phi(phi, from), block));
                    }
                }
            }
            for &id in &air.blocks[block].body {
                home[id as usize] = block;
                for_each_op_val(&air.inst(id).op, |value| {
                    if let V::Inst(value) = value {
                        users[value as usize].push((User::Inst(id), block));
                    }
                });
            }
            if let Some(Term::CondBr(V::Inst(value), ..) | Term::RetVal(V::Inst(value))) = air.blocks[block].term {
                users[value as usize].push((User::End, block));
            }
        }
        Self { air, dom, home, users }
    }
}

/// What is known where the branch `top` is taken.
struct Look<'a> {
    program: &'a Program<'a>,
    top: usize,
    /// The answers that led to the work: no question that needs another one is worth asking.
    answered: HashMap<V, bool>,
    /// What was found of each value; nothing while it is being looked at, which ends a circle.
    found: HashMap<u32, Option<Test>>,
}

impl Look<'_> {
    /// The sums to be made earlier for `value` to be known at the branch, in their order.
    fn sums_for(&self, value: V, sums: &mut Vec<u32>) -> bool {
        let V::Inst(id) = value else { return true };
        let home = self.program.home[id as usize];
        if home == usize::MAX {
            return false;
        }
        if self.program.dom.dominates(home, self.top) || sums.contains(&id) {
            return true;
        }
        let op = &self.program.air.inst(id).op;
        if matches!(op, Op::Load { .. }) || !is_sinkable(self.program.air, id) || !self.program.dom.dominates(self.top, home) {
            return false;
        }
        let mut is_known = sums.len() < MOST_SUMS;
        for_each_op_val(op, |value| is_known = is_known && self.sums_for(value, sums));
        sums.push(id);
        is_known && sums.len() <= MOST_SUMS
    }

    fn is_known(&self, value: V) -> bool {
        self.sums_for(value, &mut Vec::new())
    }

    /// Adds that `asked` is answered with `on`, if that can be known and can be.
    fn may_be(&self, asked: V, on: bool, tests: &mut Vec<Test>) {
        if self.answered.get(&asked).is_none_or(|answer| *answer == on) && self.is_known(asked) {
            tests.push(Test::Is(asked, on));
        }
    }

    fn is_float(&self, value: V) -> bool {
        self.program.air.value_ty(value).is_some_and(|ty| matches!(self.program.air.type_def(ty), TypeDef::Float | TypeDef::Half))
    }

    /// When `factor` is known to be zero.
    fn is_zero(&self, factor: V, depth: u32) -> Option<Test> {
        if matches!(factor, V::Const(_)) || !self.is_float(factor) {
            return None;
        }
        if self.is_known(factor) {
            return Some(Test::IsZero(factor));
        }
        let V::Inst(id) = factor else { return None };
        match self.program.air.inst(id).op {
            Op::Bin { op: BinOp::Mul, a, b, .. } if depth > 0 => {
                Test::any([a, b].into_iter().filter_map(|factor| self.is_zero(factor, depth - 1)).collect())
            }
            _ => None,
        }
    }

    /// When the program does not come to `block` after the branch.
    fn is_left_out(&self, block: usize, tests: &mut Vec<Test>) {
        let (air, dom) = (self.program.air, self.program.dom);
        let mut at = block;
        while at != self.top && dom.dominates(self.top, at) {
            if let [before] = *dom.before(at)
                && before != self.top
                && let Some(Term::CondBr(asked, yes, no)) = air.blocks[before].term
                && yes != no
            {
                self.may_be(asked, no == at, tests);
            }
            let Some(above) = dom.above(at) else { return };
            at = above;
        }
    }

    /// When it makes no difference what `value` is.
    fn does_not_count(&mut self, value: u32, depth: u32) -> Option<Test> {
        if let Some(found) = self.found.get(&value) {
            return found.clone();
        }
        if depth == 0 {
            return None;
        }
        self.found.insert(value, None);
        let found = self.look_at_the_users(value, depth);
        self.found.insert(value, found.clone());
        found
    }

    fn look_at_the_users(&mut self, value: u32, depth: u32) -> Option<Test> {
        let program = self.program;
        let mut all = Vec::new();
        for (user, block) in &program.users[value as usize] {
            // From here on another turn begins, in which all that is known now may be otherwise.
            let is_another_turn = program.dom.dominates(*block, self.top);
            let mut any = Vec::new();
            if !is_another_turn {
                match *user {
                    User::End => self.is_left_out(*block, &mut any),
                    User::Phi(phi, from) => {
                        self.is_left_out(from, &mut any);
                        if let Some(Term::CondBr(asked, yes, no)) = program.air.blocks[from].term
                            && from != self.top
                            && yes != no
                            && program.dom.dominates(self.top, from)
                        {
                            self.may_be(asked, no == *block, &mut any);
                        }
                        any.extend(self.does_not_count(phi, depth - 1));
                    }
                    User::Inst(id) => {
                        self.is_left_out(*block, &mut any);
                        self.is_lost_in(id, V::Inst(value), depth, &mut any);
                    }
                }
            }
            all.push(Test::any(any)?);
        }
        Test::all(all)
    }

    /// When the result of `id` is the same whatever `value` is, or does not count itself.
    fn is_lost_in(&mut self, id: u32, value: V, depth: u32, any: &mut Vec<Test>) {
        let air = self.program.air;
        let factors = match &air.inst(id).op {
            Op::Bin { op: BinOp::Mul, a, b, .. } => Some((*a, *b)),
            Op::Call { func, args } if air.funcs()[*func as usize].name.starts_with("air.fma.") && args[2] != value => Some((args[0], args[1])),
            &Op::Select { cond, t, f } if cond != value && t != f => {
                self.may_be(cond, f == value, any);
                None
            }
            _ => None,
        };
        if let Some((a, b)) = factors
            && a != b
        {
            any.extend(self.is_zero(if a == value { b } else { a }, 4));
        }
        if is_sinkable(air, id) && !matches!(air.inst(id).op, Op::Load { .. }) {
            any.extend(self.does_not_count(id, depth - 1));
        }
    }
}

/// What was asked on every way to `block`, and the answers that lead there.
fn answers_before(air: &AirModule, dom: &AirDom, block: usize) -> HashMap<V, bool> {
    let (mut answered, mut at) = (HashMap::new(), block);
    loop {
        if let [before] = *dom.before(at)
            && let Some(Term::CondBr(asked, yes, no)) = air.blocks[before].term
            && yes != no
        {
            answered.entry(asked).or_insert(yes == at);
        }
        let Some(above) = dom.above(at) else { return answered };
        at = above;
    }
}

/// Where the way past the work meets it again: `past` itself, or what follows if nothing is done in it.
fn joins_in(air: &AirModule, dom: &AirDom, top: usize, past: usize) -> usize {
    match air.blocks[past].term {
        Some(Term::Br(next)) if air.blocks[past].body.is_empty() && *dom.before(past) == [top] => next,
        _ => past,
    }
}

/// The blocks behind a branch that may be passed over: nothing comes in elsewhere, everything goes
/// on in `join`, and they only read and reckon.
fn work_between(air: &AirModule, dom: &AirDom, top: usize, first: usize, past: usize, join: usize) -> Option<HashSet<usize>> {
    if first == join || *dom.before(first) != [top] || !dom.dominates(top, join) {
        return None;
    }
    let (mut work, mut ahead) = (HashSet::new(), vec![first]);
    let (mut reads, mut turns) = (0, false);
    while let Some(block) = ahead.pop() {
        if block == join || !work.insert(block) {
            continue;
        }
        if !dom.dominates(first, block) {
            return None;
        }
        for &id in &air.blocks[block].body {
            match &air.inst(id).op {
                Op::Load { ptr, volatile: false, .. } => reads += u32::from(air.ptr_space(*ptr) == Some(1)),
                Op::Call { .. } => {
                    if can_wait(air, id) {
                        reads += WORTH_A_QUESTION;
                    } else if !is_sinkable(air, id) {
                        return None;
                    }
                }
                Op::Load { .. } | Op::Store { .. } | Op::AtomicRmw { .. } | Op::CmpXchg { .. } | Op::Alloca { .. } => return None,
                _ => {}
            }
        }
        let next = dom.after(air, block);
        if next.is_empty() {
            return None;
        }
        turns |= next.iter().any(|next| work.contains(next) && dom.dominates(*next, block));
        ahead.extend(next);
    }
    let comes_from_the_work = dom.before(join).iter().all(|block| *block == top || *block == past || work.contains(block));
    (comes_from_the_work && (turns || reads >= WORTH_A_QUESTION)).then_some(work)
}

fn when_nothing_counts(program: &Program, top: usize, first: usize, work: &HashSet<usize>, join: usize) -> Option<(Test, Vec<u32>)> {
    let mut look = Look { program, top, answered: answers_before(program.air, program.dom, first), found: HashMap::new() };
    let mut all = Vec::new();
    for &phi in &program.air.blocks[join].phis {
        let Op::Phi(ways) = &program.air.inst(phi).op else { return None };
        let otherwise = ways.iter().find(|(_, from)| !work.contains(from))?.0;
        if ways.iter().all(|(value, _)| *value == otherwise) || program.users[phi as usize].is_empty() {
            continue;
        }
        all.push(look.does_not_count(phi, DEEPEST)?);
    }
    let test = Test::all(all)?;
    let (mut values, mut sums) = (Vec::new(), Vec::new());
    test.values(&mut values);
    (values.len() <= MOST_QUESTIONS && values.iter().all(|value| look.sums_for(*value, &mut sums))).then_some((test, sums))
}

fn ask(air: &mut AirModule, block: usize, test: &Test) -> V {
    let truth = air.i1();
    match test {
        &Test::Is(value, true) => value,
        &Test::Is(value, false) => {
            let yes = air.c_i1(true);
            air.emit(block, truth, Op::Bin { op: BinOp::Xor, a: value, b: yes, fast_math: 0 })
        }
        &Test::IsZero(value) => {
            let is_half = air.value_ty(value).is_some_and(|ty| matches!(air.type_def(ty), TypeDef::Half));
            let zero = if is_half { air.c_f16(0) } else { air.c_f32(0) };
            air.emit(block, truth, Op::Cmp { pred: SAME, a: value, b: zero })
        }
        Test::Any(tests) | Test::All(tests) => {
            let op = if matches!(test, Test::Any(_)) { BinOp::Or } else { BinOp::And };
            let mut asked = tests.iter().map(|test| ask(air, block, test)).collect::<Vec<V>>().into_iter();
            let first = asked.next().expect("a test of several has several");
            asked.fold(first, |a, b| air.emit(block, truth, Op::Bin { op, a, b, fast_math: 0 }))
        }
    }
}

pub(super) fn pass_over_what_does_not_count(air: &mut AirModule) {
    if air.blocks.is_empty() {
        return;
    }
    let dom = AirDom::compute(air);
    // The blocks and the ways between them stay as they are; only what a branch asks changes.
    for &top in dom.order() {
        let Some(Term::CondBr(asked, yes, no)) = air.blocks[top].term else { continue };
        for (first, past) in [(yes, no), (no, yes)] {
            let join = joins_in(air, &dom, top, past);
            let Some(work) = work_between(air, &dom, top, first, past, join) else { continue };
            let program = Program::of(air, &dom);
            let Some((test, sums)) = when_nothing_counts(&program, top, first, &work, join) else { continue };
            let homes: Vec<usize> = sums.iter().map(|sum| program.home[*sum as usize]).collect();
            for (&sum, home) in sums.iter().zip(homes) {
                air.blocks[home].body.retain(|id| *id != sum);
                air.blocks[top].body.push(sum);
            }
            let nothing = ask(air, top, &test);
            let truth = air.i1();
            let term = if first == yes {
                let something = ask(air, top, &Test::Is(nothing, false));
                let both = air.emit(top, truth, Op::Bin { op: BinOp::And, a: asked, b: something, fast_math: 0 });
                Term::CondBr(both, yes, no)
            } else {
                let either = air.emit(top, truth, Op::Bin { op: BinOp::Or, a: asked, b: nothing, fast_math: 0 });
                Term::CondBr(either, yes, no)
            };
            air.blocks[top].term = Some(term);
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::bitcode::Ty;
    use super::*;

    struct Random(u64);

    impl Random {
        fn below(&mut self, end: usize) -> usize {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (self.0 >> 33) as usize % end
        }

        fn one_of(&mut self, values: &[V]) -> V {
            values[self.below(values.len())]
        }
    }

    const NUMBERS: usize = 4;
    const READ: &str = "air.read_texture_buffer_1d.v4f32";

    /// Programs of branches, loops, reads and sums, with a write now and then.
    struct Maker {
        air: AirModule,
        random: Random,
        float: Ty,
        truth: Ty,
        read: u32,
        fma: u32,
        block: usize,
    }

    impl Maker {
        fn new(seed: u64) -> Self {
            let mut air = AirModule::new();
            let (float, truth) = (air.f32(), air.i1());
            let out = air.ptr(float, 1);
            air.define_entry("main", [vec![float; NUMBERS], vec![out]].concat());
            let read = air.declare_fn(READ, float, vec![float], 4);
            let fma = air.declare_fn("air.fma.f32", float, vec![float; 3], 3);
            let block = air.add_block();
            Self { air, random: Random(seed), float, truth, read, fma, block }
        }

        fn emit(&mut self, ty: Ty, op: Op) -> V {
            self.air.emit(self.block, ty, op)
        }

        fn question(&mut self, floats: &[V]) -> V {
            let (a, b) = (self.random.one_of(floats), self.random.one_of(floats));
            self.emit(self.truth, Op::Cmp { pred: 4, a, b })
        }

        fn write(&mut self, val: V) {
            let void = self.air.void();
            self.emit(void, Op::Store { ptr: V::Arg(NUMBERS as u32), val, align_log2: 2, volatile: false });
        }

        fn steps(&mut self, floats: &mut Vec<V>, truths: &mut Vec<V>, depth: usize) {
            for _ in 0..2 + self.random.below(5) {
                let [a, b, c] = [(); 3].map(|()| self.random.one_of(floats));
                let made = match self.random.below(if depth == 0 { 9 } else { 14 }) {
                    0..3 => self.emit(self.float, Op::Bin { op: BinOp::Mul, a, b, fast_math: 0 }),
                    3 | 4 => self.emit(self.float, Op::Call { func: self.fma, args: vec![a, b, c] }),
                    5 if !truths.is_empty() => {
                        let cond = self.random.one_of(truths);
                        self.emit(self.float, Op::Select { cond, t: a, f: b })
                    }
                    6 => {
                        let question = self.question(floats);
                        truths.push(question);
                        continue;
                    }
                    7 if self.random.below(4) == 0 => {
                        self.write(a);
                        continue;
                    }
                    9..13 => self.branch(floats, truths, depth - 1),
                    13 => self.turns(floats, truths, depth - 1),
                    _ => self.emit(self.float, Op::Call { func: self.read, args: vec![a] }),
                };
                floats.push(made);
            }
        }

        fn branch(&mut self, floats: &[V], truths: &[V], depth: usize) -> V {
            let asked = if truths.is_empty() { self.question(floats) } else { self.random.one_of(truths) };
            let (top, work, join) = (self.block, self.air.add_block(), self.air.add_block());
            let past = if self.random.below(2) == 0 { join } else { self.air.add_block() };
            let (yes, no) = if self.random.below(2) == 0 { (work, past) } else { (past, work) };
            self.air.terminate(top, Term::CondBr(asked, yes, no));
            self.block = work;
            let mut inner = floats.to_vec();
            self.steps(&mut inner, &mut truths.to_vec(), depth);
            let (made, end) = (inner[inner.len() - 1], self.block);
            self.air.terminate(end, Term::Br(join));
            if past != join {
                self.air.terminate(past, Term::Br(join));
            }
            self.block = join;
            let otherwise = self.random.one_of(floats);
            self.emit(self.float, Op::Phi(vec![(made, end), (otherwise, if past == join { top } else { past })]))
        }

        /// Three turns, each of which has what the last one made.
        fn turns(&mut self, floats: &[V], truths: &[V], depth: usize) -> V {
            let (before, head, after) = (self.block, self.air.add_block(), self.air.add_block());
            self.air.terminate(before, Term::Br(head));
            self.block = head;
            let (count, carried) = (self.emit(self.float, Op::Phi(vec![])), self.emit(self.float, Op::Phi(vec![])));
            let mut inner = [floats, &[carried]].concat();
            let mut asked = truths.to_vec();
            self.steps(&mut inner, &mut asked, depth);
            if depth > 0 {
                let last = self.branch(&inner, &asked, depth - 1);
                inner.push(last);
            }
            let [none, one, three] = [0.0f32, 1.0, 3.0].map(|number| self.air.c_f32(number.to_bits()));
            let next = self.emit(self.float, Op::Call { func: self.fma, args: vec![one, one, count] });
            let more = self.emit(self.truth, Op::Cmp { pred: 4, a: next, b: three });
            let (made, end, first) = (inner[inner.len() - 1], self.block, self.random.one_of(floats));
            self.air.set_phi_incoming(count, vec![(none, before), (next, end)]);
            self.air.set_phi_incoming(carried, vec![(first, before), (made, end)]);
            self.air.terminate(end, Term::CondBr(more, head, after));
            self.block = after;
            self.random.one_of(&inner)
        }
    }

    /// What the program writes, in its order, and how often it reads.
    fn run(air: &AirModule, numbers: [f32; NUMBERS]) -> (Vec<f32>, usize) {
        let mut values: HashMap<u32, f32> = HashMap::new();
        let of = |values: &HashMap<u32, f32>, value: V| match value {
            V::Arg(at) => numbers[at as usize],
            V::Inst(id) => values[&id],
            V::Const(_) => match air.const_f32(value) {
                Some(bits) => f32::from_bits(bits),
                None => f32::from(u8::from(air.const_int(value) != Some(0))),
            },
            _ => panic!("no number"),
        };
        let (mut written, mut reads, mut before, mut block) = (Vec::new(), 0, 0, 0);
        loop {
            let phis: Vec<(u32, f32)> = air.blocks[block].phis.iter().map(|&phi| {
                let Op::Phi(ways) = &air.inst(phi).op else { panic!("no phi") };
                (phi, of(&values, ways.iter().find(|(_, from)| *from == before).expect("a way").0))
            }).collect();
            values.extend(phis);
            for &id in &air.blocks[block].body {
                let get = |value: V| of(&values, value);
                let truth = |is: bool| f32::from(u8::from(is));
                let made = match &air.inst(id).op {
                    &Op::Bin { op, a, b, .. } => match op {
                        BinOp::Mul => get(a) * get(b),
                        BinOp::Xor => truth(get(a) != get(b)),
                        BinOp::And => get(a) * get(b),
                        BinOp::Or => get(a).max(get(b)),
                        _ => panic!("no such sum"),
                    },
                    &Op::Cmp { pred, a, b } => truth(if pred == SAME { get(a) == get(b) } else { get(a) < get(b) }),
                    &Op::Select { cond, t, f } => get(if get(cond) != 0.0 { t } else { f }),
                    Op::Call { func, args } if air.funcs()[*func as usize].name == READ => {
                        reads += 1;
                        (get(args[0]) * 1.7).sin() + 0.25
                    }
                    Op::Call { args, .. } => get(args[0]).mul_add(get(args[1]), get(args[2])),
                    Op::Store { val, .. } => {
                        written.push(get(*val));
                        continue;
                    }
                    _ => panic!("no such step"),
                };
                values.insert(id, made.clamp(-1e3, 1e3));
            }
            before = block;
            block = match air.blocks[block].term.expect("an end") {
                Term::Br(next) => next,
                Term::CondBr(asked, yes, no) => if of(&values, asked) != 0.0 { yes } else { no },
                _ => return (written, reads),
            };
        }
    }

    #[test]
    fn a_program_writes_the_same_and_reads_less() {
        let (mut changed, mut reads_before, mut reads_after) = (0, 0, 0);
        for seed in 0..6000 {
            let [before, Maker { mut air, mut random, .. }] = [(); 2].map(|()| {
                let mut maker = Maker::new(seed);
                let (mut floats, mut truths) = ((0..NUMBERS as u32).map(V::Arg).collect(), Vec::new());
                maker.steps(&mut floats, &mut truths, 3);
                maker.write(floats[floats.len() - 1]);
                maker.write(floats[floats.len() / 2]);
                maker.air.terminate(maker.block, Term::Ret);
                maker
            });
            let before = before.air;
            pass_over_what_does_not_count(&mut air);
            if air.insts_len() == before.insts_len() {
                continue;
            }
            changed += 1;
            for _ in 0..12 {
                let numbers = [(); NUMBERS].map(|()| [0.0, 0.0, 1.0, 0.5, -2.0][random.below(5)]);
                let (as_it_was, reads) = run(&before, numbers);
                let (as_it_is, fewer) = run(&air, numbers);
                assert_eq!(as_it_was, as_it_is, "program {seed} of {numbers:?}");
                assert!(fewer <= reads, "program {seed} reads more");
                reads_before += reads;
                reads_after += fewer;
            }
        }
        assert!(changed > 300 && reads_after * 100 < reads_before * 99, "{changed} programs, {reads_before} reads became {reads_after}");
    }
}
