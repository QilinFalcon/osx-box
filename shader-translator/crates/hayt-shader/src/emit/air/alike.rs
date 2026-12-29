//! Fewer group barriers in a program whose console wave runs as several host waves.
//!
//! Where the console's wave asks all its lanes something, the host waves of the group hand their
//! answers to one another: each stores its own in the group's memory, all wait at a group barrier,
//! and each loads the others'. A barrier is dear: every thread of the group lays down all it holds
//! and takes it up again. Three things spare some of them, each with the same results:
//!
//! 1. What every thread of the group holds alike needs no hand-over: the answer of the other host
//!    waves is one's own. A value is alike when it is made only from what all threads are given
//!    alike, on a way all threads go together.
//! 2. Hand-overs that follow one another in a block and do not wait for one another's answers
//!    share one barrier: the later one stores before it too, in memory of its own.
//! 3. A barrier with nothing to order goes: one that no store of the group's memory comes before,
//!    since the barrier before it, that a load or store of the same memory follows.

use std::collections::{HashMap, HashSet};

use super::bitcode::{AirModule, BinOp, Op, Term, TypeDef, V};
use super::opt::{apply_repl, for_each_op_val};

const BARRIER: &str = "air.wg.barrier";
/// The first argument of a barrier that orders the group's memory and nothing else.
const OF_THE_GROUPS_MEMORY: i64 = 2;
const GROUPS_MEMORY: u32 = 3;
/// Unsigned less-than, as an integer comparison is numbered.
const BELOW: u8 = 36;
/// The most bytes of group memory the second way may add.
const MOST_NEW_BYTES: u32 = 8192;

fn name_of(air: &AirModule, id: u32) -> Option<&str> {
    let Op::Call { func, .. } = &air.inst(id).op else { return None };
    Some(air.funcs()[*func as usize].name.as_str())
}

fn is_barrier(air: &AirModule, id: u32) -> bool {
    let Op::Call { args, .. } = &air.inst(id).op else { return false };
    name_of(air, id) == Some(BARRIER) && args.first().and_then(|&of| air.const_int(of)) == Some(OF_THE_GROUPS_MEMORY)
}

/// A call whose answer hangs only on what it is given.
fn only_reckons(name: &str) -> bool {
    ["air.fma.", "air.fast_", "air.popcount.", "air.ctz.", "air.clz.", "air.reverse_bits."].iter().any(|kind| name.starts_with(kind))
}

/// A question to the lanes of the host wave: all give the same answer where all are given the same.
fn asks_the_wave(name: &str) -> bool {
    ["air.simd_ballot.", "air.simd_broadcast_first.", "air.simd_shuffle.", "air.simd_or.", "air.simd_and.", "air.simd_min.", "air.simd_max."]
        .iter()
        .any(|kind| name.starts_with(kind))
}

/// The places of the group's memory: which variable an address lies in, and at which index.
struct Places {
    of: HashMap<u32, (u32, V)>,
    /// Variables that are only loaded and stored, through such addresses.
    plain: HashSet<u32>,
}

impl Places {
    fn of(air: &AirModule) -> Self {
        let mut of = HashMap::new();
        let mut all = HashSet::new();
        for id in 0..air.insts_len() as u32 {
            if let Op::Gep { ptr: V::Global(variable), indices, .. } = &air.inst(id).op
                && air.ptr_space(V::Global(*variable)) == Some(GROUPS_MEMORY)
                && let [first, index] = indices.as_slice()
                && air.const_int(*first) == Some(0)
            {
                of.insert(id, (*variable, *index));
                all.insert(*variable);
            }
        }
        let mut plain = all;
        for id in 0..air.insts_len() as u32 {
            let mut used_otherwise = Vec::new();
            let mut note = |value: V| match value {
                V::Global(variable) if !of.contains_key(&id) => used_otherwise.push(variable),
                V::Inst(address) => used_otherwise.extend(of.get(&address).map(|place| place.0)),
                _ => {}
            };
            // As the address of a load or store an index into a variable is its plain use; the
            // variable itself is not, nor is an address that is stored.
            let as_it_is = match &air.inst(id).op {
                Op::Load { ptr, .. } => Some(*ptr),
                Op::Store { ptr, val, .. } => {
                    note(*val);
                    Some(*ptr)
                }
                other => {
                    for_each_op_val(other, &mut note);
                    None
                }
            };
            if let Some(V::Global(variable)) = as_it_is {
                used_otherwise.push(variable);
            }
            used_otherwise.iter().for_each(|variable| {
                plain.remove(variable);
            });
        }
        Self { of, plain }
    }

    /// The plain variable and index a load or store goes to.
    fn at(&self, address: V) -> Option<(u32, V)> {
        let V::Inst(address) = address else { return None };
        self.of.get(&address).copied().filter(|(variable, _)| self.plain.contains(variable))
    }
}

/// A number below `limit` or nothing else: `select(value < limit, value, 0)`.
fn is_below(air: &AirModule, value: V) -> Option<i64> {
    let V::Inst(id) = value else { return None };
    let Op::Select { cond: V::Inst(test), t, f } = air.inst(id).op else { return None };
    let Op::Cmp { pred: BELOW, a, b } = air.inst(test).op else { return None };
    (a == t && air.const_int(f) == Some(0)).then(|| air.const_int(b)).flatten()
}

/// The number a value always is, where that shows.
fn always(air: &AirModule, value: V, deep: u32) -> Option<i64> {
    if let Some(number) = air.const_int(value) {
        return Some(number);
    }
    let V::Inst(id) = value else { return None };
    let Op::Bin { op, a, b, .. } = air.inst(id).op else { return None };
    if deep == 0 {
        return None;
    }
    let one_of_two = |value| is_below(air, value) == Some(2);
    match (op, air.const_int(a), air.const_int(b)) {
        (BinOp::And, None, Some(-2)) if one_of_two(a) => return Some(0),
        (BinOp::And, Some(-2), None) if one_of_two(b) => return Some(0),
        (BinOp::Or, None, Some(1)) if one_of_two(a) => return Some(1),
        (BinOp::Or, Some(1), None) if one_of_two(b) => return Some(1),
        _ => {}
    }
    let (a, b) = (always(air, a, deep - 1)?, always(air, b, deep - 1)?);
    let (a32, b32) = (a as u32, b as u32);
    Some(i64::from(match op {
        BinOp::Add => a32.wrapping_add(b32),
        BinOp::Mul => a32.wrapping_mul(b32),
        BinOp::Shl if b32 < 32 => a32 << b32,
        BinOp::And => a32 & b32,
        BinOp::Or => a32 | b32,
        _ => return None,
    }))
}

fn ways_on(term: Option<Term>) -> Vec<usize> {
    match term {
        Some(Term::Br(to)) => vec![to],
        Some(Term::CondBr(_, yes, no)) if yes == no => vec![yes],
        Some(Term::CondBr(_, yes, no)) => vec![yes, no],
        _ => Vec::new(),
    }
}

/// For every block, the blocks every way from it to the end goes through, itself among them.
fn met_on_every_way_on(air: &AirModule) -> Vec<Vec<u64>> {
    let count = air.blocks.len();
    let words = count.div_ceil(64);
    let mut met = vec![vec![u64::MAX; words]; count];
    let mut changed = true;
    while changed {
        changed = false;
        for block in (0..count).rev() {
            let ways = ways_on(air.blocks[block].term);
            let mut now = if ways.is_empty() { vec![0; words] } else { vec![u64::MAX; words] };
            for way in ways {
                for (word, other) in now.iter_mut().zip(&met[way]) {
                    *word &= other;
                }
            }
            now[block / 64] |= 1 << (block % 64);
            if now != met[block] {
                met[block] = now;
                changed = true;
            }
        }
    }
    met
}

/// Which values the threads of a group may hold unlike one another.
struct Unlike<'a> {
    air: &'a AirModule,
    places: &'a Places,
    values: Vec<bool>,
    /// Blocks not every thread of the group comes through as often as every other.
    blocks: Vec<bool>,
    /// Loads of the group's memory with a barrier before them in their block and no store between.
    settled: HashSet<u32>,
    memory_is_written: bool,
}

impl<'a> Unlike<'a> {
    fn of(air: &'a AirModule, places: &'a Places) -> Self {
        let mut settled = HashSet::new();
        let mut memory_is_written = false;
        for block in &air.blocks {
            let mut after_a_barrier = false;
            for &id in &block.body {
                match &air.inst(id).op {
                    _ if is_barrier(air, id) => after_a_barrier = true,
                    Op::Load { ptr, .. } if air.ptr_space(*ptr) == Some(GROUPS_MEMORY) && after_a_barrier => {
                        settled.insert(id);
                    }
                    Op::Store { ptr, .. } | Op::AtomicRmw { ptr, .. } | Op::CmpXchg { ptr, .. } => match air.ptr_space(*ptr) {
                        Some(GROUPS_MEMORY) => after_a_barrier = false,
                        Some(1) => memory_is_written = true,
                        _ => {}
                    },
                    Op::Call { .. } => memory_is_written |= name_of(air, id).is_some_and(|name| name.starts_with("air.atomic")),
                    _ => {}
                }
            }
        }
        let mut unlike =
            Self { air, places, values: vec![false; air.insts_len()], blocks: vec![false; air.blocks.len()], settled, memory_is_written };
        let met = met_on_every_way_on(air);
        loop {
            let mut changed = false;
            for block in &air.blocks {
                for &id in block.phis.iter().chain(&block.body) {
                    if !unlike.values[id as usize] && unlike.is_made_unlike(id) {
                        unlike.values[id as usize] = true;
                        changed = true;
                    }
                }
            }
            for (block, description) in air.blocks.iter().enumerate() {
                let Some(Term::CondBr(asked, yes, no)) = description.term else { continue };
                if yes == no || !unlike.is(asked) {
                    continue;
                }
                let mut left = vec![yes, no];
                while let Some(next) = left.pop() {
                    if met[block][next / 64] >> (next % 64) & 1 == 0 && !unlike.blocks[next] {
                        unlike.blocks[next] = true;
                        changed = true;
                        left.extend(ways_on(air.blocks[next].term));
                    }
                }
            }
            if !changed {
                return unlike;
            }
        }
    }

    fn is(&self, value: V) -> bool {
        match value {
            V::Inst(id) => self.values[id as usize] && always(self.air, value, 4).is_none(),
            // The thread's own numbers; an address is given to all alike.
            V::Arg(_) => self.air.ptr_space(value).is_none(),
            V::Const(_) | V::Global(_) | V::Func(_) => false,
        }
    }

    fn is_made_unlike(&self, id: u32) -> bool {
        let air = self.air;
        let op = &air.inst(id).op;
        let mut of_unlike = false;
        for_each_op_val(op, |value| of_unlike |= self.is(value));
        match op {
            Op::Phi(ways) => ways.iter().any(|&(value, from)| {
                let asks_unlike = matches!(air.blocks[from].term, Some(Term::CondBr(asked, yes, no)) if yes != no && self.is(asked));
                self.is(value) || self.blocks[from] || asks_unlike
            }),
            Op::Load { ptr, volatile, .. } => match air.ptr_space(*ptr) {
                _ if *volatile => true,
                Some(GROUPS_MEMORY) => !self.settled.contains(&id) || self.places.at(*ptr).is_none_or(|(_, index)| self.is(index)),
                Some(1) => of_unlike || self.memory_is_written,
                Some(2) => of_unlike,
                _ => true,
            },
            Op::Call { .. } => {
                let name = name_of(air, id).unwrap_or_default();
                of_unlike || !(only_reckons(name) || asks_the_wave(name))
            }
            Op::Alloca { .. } | Op::AtomicRmw { .. } | Op::CmpXchg { .. } => true,
            _ => of_unlike,
        }
    }
}

/// How a store's index runs over the host waves: `wave * step + rest`, or one place for all (`step` 0).
fn steps_of(air: &AirModule, index: V) -> (u32, u32) {
    if let Some(place) = always(air, index, 4) {
        return (0, place as u32);
    }
    if let V::Inst(id) = index
        && let Op::Bin { op, a, b, .. } = air.inst(id).op
    {
        match (op, air.const_int(b)) {
            (BinOp::Mul, Some(step)) if step > 0 => return (step as u32, 0),
            (BinOp::Shl, Some(shift)) if (0..16).contains(&shift) => return (1 << shift, 0),
            (BinOp::Add, Some(more)) if more >= 0 => {
                let (step, rest) = steps_of(air, a);
                if step > 0 {
                    return (step, rest + more as u32);
                }
            }
            _ => {}
        }
    }
    (1, 0)
}

/// A store before a barrier whose loads after it are followed.
struct Stored {
    store: u32,
    step: u32,
    rest: u32,
    value: V,
    waited: bool,
    is_still_read: bool,
}

/// Whether every load of a variable finds, in its own block, a store to it and then a barrier.
fn variables_handed_over_in_one_block(air: &AirModule, places: &Places) -> HashSet<u32> {
    let mut kept = places.plain.clone();
    for block in &air.blocks {
        let mut stored: HashMap<u32, bool> = HashMap::new();
        for &id in &block.body {
            match &air.inst(id).op {
                _ if is_barrier(air, id) => stored.values_mut().for_each(|waited| *waited = true),
                Op::Store { ptr, .. } => {
                    if let Some((variable, _)) = places.at(*ptr) {
                        stored.insert(variable, false);
                    }
                }
                Op::Load { ptr, .. } => {
                    if let Some((variable, _)) = places.at(*ptr)
                        && stored.get(&variable) != Some(&true)
                    {
                        kept.remove(&variable);
                    }
                }
                _ => {}
            }
        }
    }
    kept
}

/// The first way: loads of what all threads stored alike become the value itself, and the stores
/// nobody loads any more go.
fn leave_out_what_all_hold_alike(air: &mut AirModule) -> bool {
    let places = Places::of(air);
    let in_one_block = variables_handed_over_in_one_block(air, &places);
    let mut instead: Vec<Option<V>> = vec![None; air.insts_len()];
    let mut unread: HashSet<u32> = HashSet::new();
    {
        let unlike = Unlike::of(air, &places);
        for (block, description) in air.blocks.iter().enumerate() {
            let mut stored: HashMap<(u32, u32), Stored> = HashMap::new();
            let mut steps: HashMap<u32, u32> = HashMap::new();
            let mut done = |stored: Stored| {
                if !stored.is_still_read {
                    unread.insert(stored.store);
                }
            };
            for &id in &description.body {
                match &air.inst(id).op {
                    _ if is_barrier(air, id) => stored.values_mut().for_each(|stored| stored.waited = true),
                    Op::Store { ptr, val, .. } => {
                        let Some((variable, index)) = places.at(*ptr).filter(|(variable, _)| in_one_block.contains(variable)) else { continue };
                        let (step, rest) = steps_of(air, index);
                        if steps.insert(variable, step).is_some_and(|before| before != step) {
                            stored.values_mut().filter(|other| places.at(store_address(air, other.store)).is_some_and(|at| at.0 == variable)).for_each(|other| other.is_still_read = true);
                        }
                        let new = Stored { store: id, step, rest, value: *val, waited: false, is_still_read: false };
                        if let Some(before) = stored.insert((variable, rest), new) {
                            done(before);
                        }
                    }
                    Op::Load { ptr, .. } => {
                        let Some((variable, index)) = places.at(*ptr).filter(|(variable, _)| in_one_block.contains(variable)) else { continue };
                        let step = steps.get(&variable).copied().unwrap_or(1);
                        let rest = always(air, index, 4).map(|place| if step == 0 { place as u32 } else { place as u32 % step });
                        let Some(found) = rest.and_then(|rest| stored.get_mut(&(variable, rest))) else {
                            // Another store's place: all stores of the variable stay.
                            stored.iter_mut().filter(|(key, _)| key.0 == variable).for_each(|(_, other)| other.is_still_read = true);
                            continue;
                        };
                        let alike = found.waited
                            && found.step == step
                            && !unlike.blocks[block]
                            && !unlike.is(found.value)
                            && air.value_ty(found.value) == Some(air.inst(id).ty);
                        if alike {
                            instead[id as usize] = Some(found.value);
                        } else {
                            found.is_still_read = true;
                        }
                    }
                    _ => {}
                }
            }
            stored.into_values().for_each(&mut done);
        }
    }
    if instead.iter().all(Option::is_none) {
        return false;
    }
    apply_repl(air, &instead);
    for block in &mut air.blocks {
        block.body.retain(|id| !unread.contains(id));
    }
    true
}

fn store_address(air: &AirModule, store: u32) -> V {
    match air.inst(store).op {
        Op::Store { ptr, .. } => ptr,
        _ => V::Inst(store),
    }
}

/// Whether what `value` is made of in the block from `from` on can be made before `from`: `moved`
/// takes what has to go there.
fn can_be_made_before(air: &AirModule, value: V, at: &HashMap<u32, usize>, from: usize, moved: &mut HashSet<u32>) -> bool {
    let V::Inst(id) = value else { return true };
    let Some(&place) = at.get(&id) else { return true };
    if place < from || moved.contains(&id) {
        return true;
    }
    let op = &air.inst(id).op;
    let stays = match op {
        Op::Bin { .. } | Op::Cast { .. } | Op::Cmp { .. } | Op::Select { .. } | Op::ExtractElement { .. } | Op::InsertElement { .. } => false,
        Op::ExtractValue { .. } | Op::InsertValue { .. } | Op::Gep { .. } => false,
        Op::Call { .. } => !name_of(air, id).is_some_and(|name| only_reckons(name) || asks_the_wave(name)),
        _ => true,
    };
    if stays {
        return false;
    }
    let mut can = true;
    for_each_op_val(op, |part| can &= can_be_made_before(air, part, at, from, moved));
    if can {
        moved.insert(id);
    }
    can
}

/// The second way, in one block: the stores between two barriers go before the first, into memory
/// of their own. The second barrier then orders nothing unless something else needs it, which the
/// third way finds out. True if something changed.
fn share_a_barrier(air: &mut AirModule, block: usize, in_one_block: &HashSet<u32>, new_bytes: &mut u32) -> bool {
    let places = Places::of(air);
    let body = air.blocks[block].body.clone();
    let at: HashMap<u32, usize> = body.iter().enumerate().map(|(place, &id)| (id, place)).collect();
    let barriers: Vec<usize> = (0..body.len()).filter(|&place| is_barrier(air, body[place])).collect();
    for pair in barriers.windows(2) {
        let (first, second) = (pair[0], pair[1]);
        let mut stores = Vec::new();
        let mut moved = HashSet::new();
        let mut can = true;
        for &id in &body[first + 1..second] {
            match &air.inst(id).op {
                Op::Store { ptr, val, .. } if air.ptr_space(*ptr) == Some(GROUPS_MEMORY) => {
                    let handed_over = places.at(*ptr).filter(|(variable, _)| in_one_block.contains(variable));
                    let Some((variable, index)) = handed_over else {
                        can = false;
                        break;
                    };
                    can &= can_be_made_before(air, *val, &at, first, &mut moved) && can_be_made_before(air, index, &at, first, &mut moved);
                    stores.push((id, variable, index));
                }
                // A load of what was stored since the first barrier, or anything else done to the
                // group's memory there, needs the second.
                Op::Load { ptr, .. } if air.ptr_space(*ptr) == Some(GROUPS_MEMORY) => {
                    can &= stores.is_empty() && places.at(*ptr).is_some();
                }
                Op::AtomicRmw { ptr, .. } | Op::CmpXchg { ptr, .. } if air.ptr_space(*ptr) == Some(GROUPS_MEMORY) => can = false,
                _ => {}
            }
        }
        if !can || stores.is_empty() {
            continue;
        }
        // Each variable stored to gets one of its own, and the loads that follow in the block read it.
        let mut own: HashMap<u32, V> = HashMap::new();
        for &(_, variable, _) in &stores {
            if own.contains_key(&variable) {
                continue;
            }
            let V::Inst(address) = store_address(air, stores.iter().find(|store| store.1 == variable).map_or(0, |store| store.0)) else { return false };
            let Op::Gep { pointee, .. } = air.inst(address).op else { return false };
            let TypeDef::Array(count, _) = *air.type_def(pointee) else { return false };
            *new_bytes += count * 4;
            if *new_bytes > MOST_NEW_BYTES {
                return false;
            }
            let name = format!("shared_{block}_{}_{variable}", body[second]);
            let V::Const(nothing_yet) = air.c_undef(pointee) else { return false };
            own.insert(variable, air.add_global(&name, pointee, GROUPS_MEMORY, Some(nothing_yet), true, 2));
        }
        let again = |air: &mut AirModule, address: V, new: V| -> Option<u32> {
            let V::Inst(address) = address else { return None };
            let (ty, Op::Gep { inbounds, pointee, indices, .. }) = (air.inst(address).ty, air.inst(address).op.clone()) else { return None };
            Some(air.new_inst(ty, Op::Gep { inbounds, pointee, ptr: new, indices }))
        };
        let mut before: Vec<u32> = body[first + 1..second].iter().copied().filter(|id| moved.contains(id)).collect();
        let mut left_out: HashSet<u32> = moved.clone();
        for &(store, variable, _) in &stores {
            let Some(address) = again(air, store_address(air, store), own[&variable]) else { return false };
            if let Op::Store { ptr, .. } = &mut air.inst_mut(store).op {
                *ptr = V::Inst(address);
            }
            before.extend([address, store]);
            left_out.insert(store);
        }
        let mut new_body: Vec<u32> = body[..first].to_vec();
        new_body.extend(before);
        let mut stored_anew: HashSet<u32> = HashSet::new();
        for (place, &id) in body.iter().enumerate().skip(first) {
            if left_out.contains(&id) {
                continue;
            }
            if place > second {
                match air.inst(id).op.clone() {
                    Op::Store { ptr, .. } => {
                        if let Some((variable, _)) = places.at(ptr) {
                            stored_anew.insert(variable);
                        }
                    }
                    Op::Load { ptr, .. } => {
                        if let Some((variable, _)) = places.at(ptr)
                            && !stored_anew.contains(&variable)
                            && let Some(&new) = own.get(&variable)
                        {
                            let Some(address) = again(air, ptr, new) else { return false };
                            if let Op::Load { ptr, .. } = &mut air.inst_mut(id).op {
                                *ptr = V::Inst(address);
                            }
                            new_body.push(address);
                        }
                    }
                    _ => {}
                }
            }
            new_body.push(id);
        }
        air.blocks[block].body = new_body;
        return true;
    }
    false
}

fn share_the_barriers(air: &mut AirModule) -> bool {
    let in_one_block = variables_handed_over_in_one_block(air, &Places::of(air));
    let mut new_bytes = 0;
    let mut changed = false;
    for block in 0..air.blocks.len() {
        while share_a_barrier(air, block, &in_one_block, &mut new_bytes) {
            changed = true;
        }
    }
    changed
}

/// Which variables of the group's memory are stored to and which are loaded, between two barriers.
#[derive(Clone, PartialEq, Default)]
struct Touched {
    stored: Vec<u64>,
    loaded: Vec<u64>,
}

impl Touched {
    fn none(words: usize) -> Self {
        Self { stored: vec![0; words], loaded: vec![0; words] }
    }

    fn add(&mut self, other: &Self) {
        self.stored.iter_mut().zip(&other.stored).for_each(|(word, more)| *word |= more);
        self.loaded.iter_mut().zip(&other.loaded).for_each(|(word, more)| *word |= more);
    }

    /// Whether what came before must be over before what comes after begins.
    fn must_come_before(&self, after: &Self) -> bool {
        let meets = |a: &[u64], b: &[u64]| a.iter().zip(b).any(|(a, b)| a & b != 0);
        meets(&self.stored, &after.stored) || meets(&self.stored, &after.loaded) || meets(&self.loaded, &after.stored)
    }
}

/// What a block does to the group's memory, in its order.
#[derive(Clone, Copy)]
enum Step {
    Barrier(u32),
    /// The variable, none for an address that is not found; whether it is stored to, and loaded.
    Touch(Option<u32>, bool, bool),
}

fn step_of(air: &AirModule, id: u32) -> Option<Step> {
    if is_barrier(air, id) {
        return Some(Step::Barrier(id));
    }
    let (address, stores, loads) = match &air.inst(id).op {
        Op::Load { ptr, .. } => (*ptr, false, true),
        Op::Store { ptr, .. } => (*ptr, true, false),
        Op::AtomicRmw { ptr, .. } | Op::CmpXchg { ptr, .. } => (*ptr, true, true),
        _ => return None,
    };
    if air.ptr_space(address) != Some(GROUPS_MEMORY) {
        return None;
    }
    let variable = match address {
        V::Global(variable) => Some(variable),
        V::Inst(inner) => match &air.inst(inner).op {
            Op::Gep { ptr: V::Global(variable), .. } => Some(*variable),
            _ => None,
        },
        _ => None,
    };
    Some(Step::Touch(variable, stores, loads))
}

impl Touched {
    fn take(&mut self, step: Step) {
        let Step::Touch(variable, stores, loads) = step else { return };
        let mark = |words: &mut Vec<u64>| match variable {
            Some(variable) if (variable as usize) < words.len() * 64 => words[variable as usize / 64] |= 1 << (variable % 64),
            _ => words.iter_mut().for_each(|word| *word = u64::MAX),
        };
        if stores {
            mark(&mut self.stored);
        }
        if loads {
            mark(&mut self.loaded);
        }
    }
}

/// A barrier that orders nothing, if there is one.
fn a_barrier_that_orders_nothing(steps: &[Vec<Step>], ways: &[Vec<usize>], preds: &[Vec<usize>], words: usize) -> Option<u32> {
    let count = steps.len();
    // What was touched since the last barrier when a block ends, and until the next when it begins.
    let mut at_the_end = vec![Touched::none(words); count];
    let mut at_the_start = vec![Touched::none(words); count];
    let mut changed = true;
    while changed {
        changed = false;
        for block in 0..count {
            let mut now = Touched::none(words);
            preds[block].iter().for_each(|&from| now.add(&at_the_end[from]));
            for &step in &steps[block] {
                match step {
                    Step::Barrier(_) => now = Touched::none(words),
                    touch => now.take(touch),
                }
            }
            if now != at_the_end[block] {
                at_the_end[block] = now;
                changed = true;
            }
        }
        for block in (0..count).rev() {
            let mut now = Touched::none(words);
            ways[block].iter().for_each(|&to| now.add(&at_the_start[to]));
            for &step in steps[block].iter().rev() {
                match step {
                    Step::Barrier(_) => now = Touched::none(words),
                    touch => now.take(touch),
                }
            }
            if now != at_the_start[block] {
                at_the_start[block] = now;
                changed = true;
            }
        }
    }
    for block in 0..count {
        for (place, &step) in steps[block].iter().enumerate() {
            let Step::Barrier(id) = step else { continue };
            let mut before = Touched::none(words);
            let mut reaches_the_start = true;
            for &earlier in steps[block][..place].iter().rev() {
                if matches!(earlier, Step::Barrier(_)) {
                    reaches_the_start = false;
                    break;
                }
                before.take(earlier);
            }
            if reaches_the_start {
                preds[block].iter().for_each(|&from| before.add(&at_the_end[from]));
            }
            let mut after = Touched::none(words);
            let mut reaches_the_end = true;
            for &later in &steps[block][place + 1..] {
                if matches!(later, Step::Barrier(_)) {
                    reaches_the_end = false;
                    break;
                }
                after.take(later);
            }
            if reaches_the_end {
                ways[block].iter().for_each(|&to| after.add(&at_the_start[to]));
            }
            if !before.must_come_before(&after) {
                return Some(id);
            }
        }
    }
    None
}

/// The third way. One barrier at a time: of two side by side, each sees the other as the one
/// that orders.
fn leave_out_the_barriers_that_order_nothing(air: &mut AirModule, variables: usize) {
    let words = variables.div_ceil(64).max(1);
    let count = air.blocks.len();
    let ways: Vec<Vec<usize>> = air.blocks.iter().map(|block| ways_on(block.term)).collect();
    let mut preds: Vec<Vec<usize>> = vec![Vec::new(); count];
    for (block, ways) in ways.iter().enumerate() {
        ways.iter().for_each(|&to| preds[to].push(block));
    }
    let mut steps: Vec<Vec<Step>> = air.blocks.iter().map(|block| block.body.iter().filter_map(|&id| step_of(air, id)).collect()).collect();
    let mut gone: HashSet<u32> = HashSet::new();
    while let Some(barrier) = a_barrier_that_orders_nothing(&steps, &ways, &preds, words) {
        gone.insert(barrier);
        steps.iter_mut().for_each(|steps| steps.retain(|step| !matches!(step, Step::Barrier(id) if *id == barrier)));
    }
    for block in &mut air.blocks {
        block.body.retain(|id| !gone.contains(id));
    }
}

/// The count of variables, for the sets of them.
fn variables_of(air: &AirModule) -> usize {
    let mut most = 0;
    for id in 0..air.insts_len() as u32 {
        for_each_op_val(&air.inst(id).op, |value| {
            if let V::Global(variable) = value {
                most = most.max(variable as usize + 1);
            }
        });
    }
    most
}

pub(super) fn spare_the_group_barriers(air: &mut AirModule) {
    // A trial for the clock only: every thread reads back what it stored itself, no barrier. The
    // results are those of the host wave alone.
    if std::env::var_os("HAYT_TRIAL_OWN").is_some() {
        let places = Places::of(air);
        let mut repl: Vec<Option<V>> = vec![None; air.insts_len()];
        let mut barriers: HashSet<u32> = HashSet::new();
        for block in 0..air.blocks.len() {
            let mut last: HashMap<u32, V> = HashMap::new();
            for &id in &air.blocks[block].body {
                if is_barrier(air, id) {
                    barriers.insert(id);
                    continue;
                }
                match &air.inst(id).op {
                    Op::Store { ptr, val, .. } => {
                        if let Some((variable, _)) = places.at(*ptr) {
                            last.insert(variable, *val);
                        }
                    }
                    Op::Load { ptr, .. } => {
                        if let Some((variable, _)) = places.at(*ptr)
                            && let Some(&own) = last.get(&variable)
                            && air.value_ty(own) == Some(air.inst(id).ty)
                        {
                            repl[id as usize] = Some(own);
                        }
                    }
                    _ => {}
                }
            }
        }
        let read_back = repl.iter().flatten().count();
        eprintln!("own: {read_back} loads read back, {} barriers gone", barriers.len());
        apply_repl(air, &repl);
        air.blocks.iter_mut().for_each(|block| block.body.retain(|id| !barriers.contains(id)));
        return;
    }
    // Trials for the clock only, the results are wrong: one barrier less, by its number.
    if let Some(one) = std::env::var("HAYT_TRIAL_DROP_BARRIER").ok().and_then(|one| one.parse::<usize>().ok()) {
        let barrier = air.blocks.iter().flat_map(|block| &block.body).copied().filter(|&id| is_barrier(air, id)).nth(one);
        air.blocks.iter_mut().for_each(|block| block.body.retain(|&id| Some(id) != barrier));
        return;
    }
    // No barrier at all, or only the first ones.
    if std::env::var_os("HAYT_TRIAL_NO_BARRIERS").is_some() {
        let kept = std::env::var("HAYT_TRIAL_NO_BARRIERS").ok().and_then(|kept| kept.parse::<usize>().ok()).unwrap_or(0);
        let barriers: HashSet<u32> = air.blocks.iter().flat_map(|block| &block.body).copied().filter(|&id| is_barrier(air, id)).skip(kept).collect();
        air.blocks.iter_mut().for_each(|block| block.body.retain(|id| !barriers.contains(id)));
        return;
    }
    if !air.blocks.iter().flat_map(|block| &block.body).any(|&id| is_barrier(air, id)) {
        return;
    }
    while leave_out_what_all_hold_alike(air) {}
    share_the_barriers(air);
    let variables = variables_of(air);
    leave_out_the_barriers_that_order_nothing(air, variables);
}
