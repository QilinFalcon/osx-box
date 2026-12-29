//! The halves of a console wave meet once, at one group barrier, wherever they are in the program.
//!
//! A console wave64 runs as two host waves. Where the console counts a lane mask over the wave in
//! code only some lanes run, the per-lane form gives each half its own count:
//!
//! ```text
//! b  = simd_ballot(cond)
//! lo = select(upper, 0, b)      upper: the thread is in the upper half of its console wave
//! hi = select(upper, b, 0)
//! ```
//!
//! The other half's word is 0 there, which is wrong when that half has lanes in the mask. A group
//! barrier needs every thread, and the place is one only some threads reach.
//!
//! Here the program gets one block every thread runs exactly once, on whatever way it takes: the
//! ways are cut where they leave the blocks from which such a place can still be reached (at the
//! place itself: right after the ballot), all cut ways lead into the one block, and from it each
//! thread goes on where it was going. In the block a thread at place `i` stores its ballot in row
//! `i` of the group's memory at its host wave, the group waits, and the thread reads row `i` at
//! the other half's wave: 0 where that half is not at the place (the rows are cleared at the
//! start), as the console counts only the lanes that are there. `lo` and `hi` then take the other
//! half's word for the 0.
//!
//! A first-lane read (`simd_broadcast_first`) the lowering left to a half meets the same way: the
//! half hands over its answer and that it is there, and the upper half takes the lower half's
//! answer where that half is at the place.
//!
//! For places outside loops. Places that lead to one another meet in rounds, each at its own
//! barrier: first those no other place leads to.

use std::collections::{HashMap, HashSet};

use super::bitcode::{AirModule, BinOp, Op, Term, TypeDef, V};
use super::idle::{Order, name_of, ways_on};
use super::opt::{for_each_op_val, map_op_vals};

/// Says what it does, for the trials (`HAYT_MEET_SAYS`).
macro_rules! says {
    ($($what:tt)*) => {
        if std::env::var_os("HAYT_MEET_SAYS").is_some() {
            eprintln!($($what)*);
        }
    };
}

const AT_LEAST: u8 = 35;
const EQUAL: u8 = 32;
const UNEQUAL: u8 = 33;
/// `air.wg.barrier`: the group's own memory is what must be there after it.
const GROUP_MEMORY: i32 = 2;
/// Host waves a row has room for.
const WAVES: i64 = 64;

/// A place: the instruction that asks the host wave, and what is made of its answer.
#[derive(Clone, Copy)]
struct Place {
    /// The ballot, or the call that reads the first lane.
    ballot: u32,
    block: usize,
    kind: Kind,
}

#[derive(Clone, Copy)]
enum Kind {
    /// The selects that make the wave's two words of a ballot: both, or the one the program reads.
    Mask { low: Option<u32>, high: Option<u32> },
    /// `simd_broadcast_first`: the console's first lane is the lower half's, where that half is at
    /// the place, else the upper half's own.
    First,
}

impl Place {
    /// The words it hands over: the answer, and for a first lane that the half is there.
    fn words(&self) -> usize {
        match self.kind {
            Kind::Mask { .. } => 1,
            Kind::First => 2,
        }
    }
}

const FIRST: &str = "air.simd_broadcast_first.u.i32";

/// A value as it was before meeting blocks carried it on: through the joins all of whose ways
/// bring the one value.
fn before_joins(air: &AirModule, mut value: V) -> V {
    for _ in 0..64 {
        let V::Inst(id) = value else { break };
        let Op::Phi(incoming) = &air.inst(id).op else { break };
        let mut brought = incoming.iter().filter(|(value, _)| matches!(value, V::Inst(_))).map(|(value, _)| *value);
        let Some(first) = brought.next() else { break };
        if !brought.all(|other| other == first) {
            break;
        }
        value = first;
    }
    value
}

/// `icmp uge (and thread, 63), 32`: the thread's number in the group.
fn thread_of(air: &AirModule, upper: V) -> Option<V> {
    let V::Inst(upper) = before_joins(air, upper) else { return None };
    let Op::Cmp { pred: AT_LEAST, a, b } = air.inst(upper).op else { return None };
    if air.const_int(b) != Some(32) {
        return None;
    }
    let V::Inst(in_wave) = before_joins(air, a) else { return None };
    let Op::Bin { op: BinOp::And, a, b, .. } = air.inst(in_wave).op else { return None };
    (air.const_int(b) == Some(63)).then_some(before_joins(air, a))
}

/// The thread's number in the group with the lanes of its host wave in their order, as the
/// lowering makes it at the start: `(simd_broadcast_first(thread) & -32) + lane`.
fn thread_in(air: &AirModule) -> Option<V> {
    air.blocks[0].body.iter().find_map(|&id| {
        let Op::Bin { op: BinOp::Add, a: V::Inst(base), .. } = air.inst(id).op else { return None };
        let Op::Bin { op: BinOp::And, a: V::Inst(first), b, .. } = air.inst(base).op else { return None };
        (air.const_int(b) == Some(-32) && name_of(air, first) == Some(FIRST)).then_some(V::Inst(id))
    })
}

fn places_of(air: &AirModule, done: &HashSet<u32>) -> Option<(Vec<Place>, V)> {
    let thread = thread_in(air)?;
    // Where the lowering left no first lane to a half, the ones that are there read a value both
    // halves have alike.
    let firsts = first_lanes_too() && crate::emit::half_read_noted("a first-lane read");
    let mut selects: HashMap<u32, (Option<u32>, Option<u32>, V)> = HashMap::new();
    let mut block_of: HashMap<u32, usize> = HashMap::new();
    let mut places = Vec::new();
    for (block, held) in air.blocks.iter().enumerate() {
        for &id in &held.body {
            block_of.insert(id, block);
            // (the first lane of the thread's own number, an argument, is the lowering's: it numbers the lanes)
            let of_a_value = matches!(&air.inst(id).op, Op::Call { args, .. } if matches!(args.first(), Some(V::Inst(_))));
            if firsts && name_of(air, id) == Some(FIRST) && of_a_value && !done.contains(&id) {
                places.push(Place { ballot: id, block, kind: Kind::First });
            }
            let Op::Select { cond, t, f } = air.inst(id).op else { continue };
            // (a ballot a meeting block carried on is no place any more: it was to meet there)
            let is_ballot = |value: V| match value {
                V::Inst(made) if name_of(air, made).is_some_and(|name| name.starts_with("air.simd_ballot.")) => Some(made),
                _ => None,
            };
            // Only the selects on the thread's half are the wave's words.
            if thread_of(air, cond) != Some(thread) {
                continue;
            }
            if air.const_int(t) == Some(0)
                && let Some(ballot) = is_ballot(f)
            {
                selects.entry(ballot).or_insert((None, None, cond)).0 = Some(id);
            } else if air.const_int(f) == Some(0)
                && let Some(ballot) = is_ballot(t)
            {
                selects.entry(ballot).or_insert((None, None, cond)).1 = Some(id);
            }
        }
    }
    for (ballot, (low, high, _)) in selects {
        if low.is_none() && high.is_none() {
            continue;
        }
        places.push(Place { ballot, block: *block_of.get(&ballot)?, kind: Kind::Mask { low, high } });
    }
    places.sort_unstable_by_key(|place| place.ballot);
    Some((places, thread))
}

/// A trial (`HAYT_MEET_FIRSTS`), off: first-lane reads meet too. Measured in the game on 29 Dec 2026
/// (ten more programs, five sun-shadow variants with 7 to 9 rounds among them): no faster, by eye
/// a frame or two slower, and no recorded dispatch proves the exchange.
pub(crate) fn first_lanes_too() -> bool {
    std::env::var_os("HAYT_MEET_FIRSTS").is_some()
}

/// The program's end, for the trials' words.
fn meeting_end(air: &AirModule, order: &Order) -> usize {
    (0..air.blocks.len()).find(|&block| order.place[block] != usize::MAX && ways_on(air.blocks[block].term).is_empty()).unwrap_or(0)
}

/// What a round came to.
enum Round {
    /// So many masks and first lanes met.
    Met(usize, usize),
    /// No place is left that not every thread reaches.
    Nothing,
    GaveUp,
}

/// See the module notes. The counts of masks and of first-lane reads that now take the other
/// half's word, if no place is left without it. Places that lead to one another meet in turn,
/// each round at a barrier of its own: first those no other place leads to.
pub(super) fn meet_at_one_barrier(air: &mut AirModule) -> Option<(usize, usize)> {
    one_end(air);
    let (mut masks, mut firsts) = (0, 0);
    let mut done: HashSet<u32> = HashSet::new();
    let mut finished = false;
    let rounds = std::env::var("HAYT_MEET_ROUNDS").ok().and_then(|rounds| rounds.parse().ok()).unwrap_or(ROUNDS);
    for _ in 0..rounds {
        match meet_once(air, &mut done) {
            Round::Met(mask, first) => {
                masks += mask;
                firsts += first;
            }
            Round::Nothing => {
                says!("meet: done, {masks} masks and {firsts} first lanes");
                finished = true;
                break;
            }
            Round::GaveUp => return None,
        }
    }
    // (a trial for the clock: fewer rounds than the program needs, kept all the same)
    if !finished && std::env::var_os("HAYT_TRIAL_MEET_ANY").is_none() {
        says!("meet: gives up, too many rounds");
        return None;
    }
    // A ballot that still stands beside a 0 is a place that was not reached.
    let ballot = |value: V| matches!(before_joins(air, value), V::Inst(made) if name_of(air, made).is_some_and(|name| name.starts_with("air.simd_ballot.")));
    let left = air.blocks.iter().flat_map(|block| &block.body).any(|&id| match air.inst(id).op {
        Op::Select { t, f, .. } => (air.const_int(t) == Some(0) && ballot(f)) || (air.const_int(f) == Some(0) && ballot(t)),
        _ => false,
    });
    if left {
        says!("meet: gives up, a mask is left");
    }
    (!left || std::env::var_os("HAYT_TRIAL_MEET_ANY").is_some()).then_some((masks, firsts))
}

/// The rounds a program may take: each is a barrier and a join of all that lives across it.
const ROUNDS: usize = 4;
const MOST_PLACES: usize = 64;


/// Several ends become one, so "every thread reaches it" is "it is above the end".
fn one_end(air: &mut AirModule) {
    let ends: Vec<usize> = (0..air.blocks.len()).filter(|&block| matches!(air.blocks[block].term, Some(Term::Ret))).collect();
    if ends.len() < 2 {
        return;
    }
    let end = air.add_block();
    air.blocks[end].term = Some(Term::Ret);
    for block in ends {
        air.blocks[block].term = Some(Term::Br(end));
    }
}

fn meet_once(air: &mut AirModule, done: &mut HashSet<u32>) -> Round {
    let Some((mut places, thread)) = places_of(air, done) else { says!("meet: gives up at 1, thread known: {}", thread_in(air).is_some()); return Round::GaveUp };
    let V::Inst(thread_id) = thread else { says!("meet: gives up at 3"); return Round::GaveUp };
    let Some(thread_at) = air.blocks[0].body.iter().position(|&id| id == thread_id) else { says!("meet: gives up at 4"); return Round::GaveUp };
    let order = Order::of(air);
    let count = air.blocks.len();
    // A loop may lie before the cut or behind it. One that holds a place leads the place to
    // itself, which is found below, after the cut of its block.
    let ends: Vec<usize> = (0..count).filter(|&block| order.place[block] != usize::MAX && ways_on(air.blocks[block].term).is_empty()).collect();
    let [end] = ends.as_slice() else { says!("meet: gives up at 6"); return Round::GaveUp };
    // Only the places not every thread reaches; a place every thread reaches has its own way.
    // More places than rounds could ever serve: not worth the look.
    if places.len() > MOST_PLACES {
        says!("meet: gives up, {} places", places.len());
        return Round::GaveUp;
    }
    // A first-lane read in a loop is not for here, whoever reaches it.
    for place in &places {
        if matches!(place.kind, Kind::First) {
            let mut seen = vec![false; count];
            let mut todo: Vec<usize> = ways_on(air.blocks[place.block].term);
            while let Some(block) = todo.pop() {
                if !std::mem::replace(&mut seen[block], true) {
                    todo.extend(ways_on(air.blocks[block].term));
                }
            }
            if seen[place.block] {
                says!("meet: gives up, a first lane read in a loop");
                return Round::GaveUp;
            }
        }
    }
    // A place every thread reaches is one too: the lowering left it to the halves all the same.
    let _ = end;
    if places.is_empty() {
        return Round::Nothing;
    }
    // Of places that lead to one another, the first ones now.
    let mut led_to = vec![false; count];
    for place in &places {
        let mut todo: Vec<usize> = ways_on(air.blocks[place.block].term);
        while let Some(block) = todo.pop() {
            if !std::mem::replace(&mut led_to[block], true) {
                todo.extend(ways_on(air.blocks[block].term));
            }
        }
    }
    places.retain(|place| !led_to[place.block]);
    if places.is_empty() {
        says!("meet: gives up, the places lead to one another");
        return Round::GaveUp;
    }
    says!("meet: {} places in {:?}", places.len(), places.iter().map(|place| place.block).collect::<Vec<_>>());
    // Several places in one block: the later ballots move up to the first, so one cut serves all.
    // A ballot asks the same lanes anywhere in its block.
    let mut cut_blocks: Vec<usize> = Vec::new();
    for place in &places {
        if !cut_blocks.contains(&place.block) {
            cut_blocks.push(place.block);
        }
    }
    let mut put_off: Vec<u32> = Vec::new();
    for &block in &cut_blocks {
        let mut body = air.blocks[block].body.clone();
        let asked: Vec<u32> = body.iter().copied().filter(|id| places.iter().any(|place| place.ballot == *id)).collect();
        let mut taken: Vec<u32> = vec![asked[0]];
        for &later in &asked[1..] {
            let first = body.iter().position(|&id| id == asked[0]).unwrap_or(0);
            let at = body.iter().position(|&id| id == later).unwrap_or(0);
            // Its operands move with it, if they only reckon with what was there before.
            let mut moved: Vec<u32> = Vec::new();
            let mut todo: Vec<u32> = vec![later];
            let mut fine = true;
            while let Some(id) = todo.pop() {
                for_each_op_val(&air.inst(id).op, |value| {
                    if let V::Inst(read) = value
                        && body[first..at].contains(&read)
                        && !moved.contains(&read)
                    {
                        fine &= matches!(air.inst(read).op, Op::Bin { .. } | Op::Cmp { .. } | Op::Cast { .. } | Op::Select { .. });
                        moved.push(read);
                        todo.push(read);
                    }
                });
            }
            if !fine || moved.iter().any(|id| asked.contains(id)) {
                // It reckons with an answer of this block: the next round's.
                put_off.push(later);
                continue;
            }
            moved.sort_unstable_by_key(|id| body.iter().position(|other| other == id));
            body.retain(|id| !moved.contains(id) && *id != later);
            let last = body.iter().rposition(|id| taken.contains(id)).unwrap_or(0);
            let first = body.iter().position(|&id| id == asked[0]).unwrap_or(0);
            let mut with: Vec<u32> = body[..first].to_vec();
            with.extend(moved);
            with.extend(body[first..=last].iter().copied());
            with.push(later);
            with.extend(body[last + 1..].iter().copied());
            body = with;
            taken.push(later);
        }
        // The selects must come behind the cut.
        let last = body.iter().rposition(|id| taken.contains(id)).unwrap_or(0);
        for place in places.iter().filter(|place| place.block == block && taken.contains(&place.ballot)) {
            if let Kind::Mask { low, high } = place.kind {
                let behind = |id: Option<u32>| id.is_none_or(|id| body.iter().position(|&other| other == id).is_none_or(|there| there > last));
                if !behind(low) || !behind(high) {
                    says!("meet: gives up, a select before the cut");
                    return Round::GaveUp;
                }
            }
        }
        air.blocks[block].body = body;
    }
    places.retain(|place| !put_off.contains(&place.ballot));

    // Each place's block is cut right after the ballot.
    let mut rest_of: Vec<usize> = Vec::new();
    for &block in &cut_blocks {
        let at = air.blocks[block].body.iter().rposition(|id| places.iter().any(|place| place.ballot == *id)).unwrap_or(0);
        let rest = air.add_block();
        let tail = air.blocks[block].body.split_off(at + 1);
        air.blocks[rest].body = tail;
        air.blocks[rest].term = air.blocks[block].term;
        air.blocks[block].term = Some(Term::Br(rest));
        for to in ways_on(air.blocks[rest].term) {
            let phis = air.blocks[to].phis.clone();
            for phi in phis {
                if let Op::Phi(incoming) = &mut air.inst_mut(phi).op {
                    incoming.iter_mut().filter(|(_, pred)| *pred == block).for_each(|(_, pred)| *pred = rest);
                }
            }
        }
        rest_of.push(rest);
    }
    let order = Order::of(air);
    let count = air.blocks.len();
    // Before the cut: the blocks from which a place can still be reached, the places among them.
    let mut before = vec![false; count];
    let mut todo: Vec<usize> = places.iter().map(|place| place.block).collect();
    while let Some(block) = todo.pop() {
        if !std::mem::replace(&mut before[block], true) {
            todo.extend(order.from[block].iter().copied());
        }
    }
    if rest_of.iter().any(|&rest| before[rest]) || !before[0] {
        { says!("meet: gives up at 10"); return Round::GaveUp };
    }
    // The cut ways, and where each leads.
    let mut ways: Vec<(usize, usize)> = Vec::new();
    for &block in &order.blocks {
        if before[block] {
            for to in ways_on(air.blocks[block].term) {
                if !before[to] {
                    ways.push((block, to));
                }
            }
        }
    }
    // Where threads go on: the places first.
    let mut goals: Vec<usize> = rest_of.clone();
    for &(_, to) in &ways {
        if !goals.contains(&to) {
            goals.push(to);
        }
    }
    says!("meet: {} ways cut, {} goals", ways.len(), goals.len());
    let i32_ty = air.i32();
    let i1_ty = air.i1();
    let void = air.void();
    let zero = air.c_i32(0);

    // What is made before the cut and read behind it.
    let mut made_in: HashMap<u32, usize> = HashMap::new();
    for (block, held) in air.blocks.iter().enumerate() {
        held.phis.iter().chain(&held.body).for_each(|&id| {
            made_in.insert(id, block);
        });
    }
    let made_before = |value: V| match value {
        V::Inst(id) => made_in.get(&id).is_some_and(|&block| before[block]),
        _ => false,
    };
    let mut carried: Vec<u32> = Vec::new();
    let mut seen: HashSet<u32> = HashSet::new();
    let mut carry = |value: V, carried: &mut Vec<u32>| {
        if made_before(value)
            && let V::Inst(id) = value
            && seen.insert(id)
        {
            carried.push(id);
        }
    };
    for block in 0..count {
        if order.place[block] == usize::MAX {
            continue;
        }
        if !before[block] {
            for &id in &air.blocks[block].body {
                for_each_op_val(&air.inst(id).op, |value| carry(value, &mut carried));
            }
            if let Some(Term::CondBr(value, ..)) | Some(Term::RetVal(value)) = air.blocks[block].term {
                carry(value, &mut carried);
            }
            for &phi in &air.blocks[block].phis {
                if let Op::Phi(incoming) = &air.inst(phi).op {
                    incoming.iter().filter(|(_, pred)| !before[*pred]).for_each(|&(value, _)| carry(value, &mut carried));
                }
            }
        }
    }

    // The new blocks: one on each cut way, the meeting block, and the blocks that send threads on.
    let on_way: Vec<usize> = ways.iter().map(|_| air.add_block()).collect();
    let meeting = air.add_block();
    let senders: Vec<usize> = (0..goals.len()).map(|at| if at == 0 { meeting } else { air.add_block() }).collect();
    let goal_at = |to: usize| goals.iter().position(|&goal| goal == to).unwrap_or(0);

    // The joins of the meeting block.
    let undef_of = |air: &mut AirModule, ty| air.c_undef(ty);
    let goal_phi = {
        let incoming = ways.iter().zip(&on_way).map(|(&(_, to), &way)| (air.c_i32(goal_at(to) as i32), way)).collect();
        air.new_inst(i32_ty, Op::Phi(incoming))
    };
    air.blocks[meeting].phis.push(goal_phi);
    // For each place: the thread's own ballot where it comes from the place, else 0.
    // The words: (place, what the thread hands over).
    let there = air.c_i32(1);
    let mut words: Vec<(usize, V)> = Vec::new();
    for (at, place) in places.iter().enumerate() {
        words.push((at, V::Inst(place.ballot)));
        if place.words() == 2 {
            words.push((at, there));
        }
    }
    let mut mine_phis: Vec<u32> = Vec::new();
    for &(at, handed) in &words {
        let incoming = ways.iter().zip(&on_way).map(|(&(from, _), &way)| (if from == places[at].block { handed } else { zero }, way)).collect();
        let phi = air.new_inst(i32_ty, Op::Phi(incoming));
        air.blocks[meeting].phis.push(phi);
        mine_phis.push(phi);
    }
    says!("meet: {} values carried", carried.len());
    if std::env::var_os("HAYT_MEET_SAYS").is_some() {
        let mut kinds: HashMap<String, usize> = HashMap::new();
        for &id in &carried {
            let kind = match &air.inst(id).op {
                Op::Call { .. } => format!("call {}", name_of(air, id).unwrap_or("?")),
                op => format!("{op:?}").split([' ', '(', '{']).next().unwrap_or("?").to_owned(),
            };
            let top = order.is_above(made_in[&id], meeting_end(air, &order));
            *kinds.entry(format!("{kind}{}", if top { " (every thread makes it)" } else { "" })).or_default() += 1;
        }
        let mut kinds: Vec<_> = kinds.into_iter().collect();
        kinds.sort_by_key(|kind| std::cmp::Reverse(kind.1));
        says!("meet: carried: {kinds:?}");
    }
    // A trial (`HAYT_TRIAL_MEET_SPILL`): what is carried goes through the thread's own memory, stored
    // where it is made and read in the blocks that use it, so the meeting block joins none of it.
    let through_memory = std::env::var_os("HAYT_TRIAL_MEET_SPILL").is_some();
    let mut slots: HashMap<u32, (V, super::bitcode::Ty)> = HashMap::new();
    if through_memory {
        let mut front: Vec<u32> = Vec::new();
        for &id in &carried {
            let ty = air.inst(id).ty;
            let slot_ty = air.ptr(ty, 0);
            let slot = air.new_inst(slot_ty, Op::Alloca { value_ty: ty, size_ty: i32_ty, size: there, align_log2: 2 });
            front.push(slot);
            slots.insert(id, (V::Inst(slot), ty));
            let keep = air.new_inst(void, Op::Store { ptr: V::Inst(slot), val: V::Inst(id), align_log2: 2, volatile: false });
            let home = made_in[&id];
            match air.blocks[home].body.iter().position(|&other| other == id) {
                Some(at) => air.blocks[home].body.insert(at + 1, keep),
                None => air.blocks[home].body.insert(0, keep),
            }
        }
        front.extend(air.blocks[0].body.iter().copied());
        air.blocks[0].body = front;
    }
    let mut carried_as: HashMap<u32, u32> = HashMap::new();
    for &id in carried.iter().filter(|_| !through_memory) {
        let ty = air.inst(id).ty;
        let nothing = undef_of(air, ty);
        let home = made_in[&id];
        let incoming = ways.iter().zip(&on_way).map(|(&(from, _), &way)| (if order.is_above(home, from) { V::Inst(id) } else { nothing }, way)).collect();
        let phi = air.new_inst(ty, Op::Phi(incoming));
        air.blocks[meeting].phis.push(phi);
        carried_as.insert(id, phi);
    }
    // The joins behind the cut that took values over a cut way take them from the meeting block.
    for (goal, &to) in goals.iter().enumerate() {
        let phis = air.blocks[to].phis.clone();
        for phi in phis {
            let Op::Phi(incoming) = air.inst(phi).op.clone() else { continue };
            if !incoming.iter().any(|(_, pred)| before[*pred]) {
                continue;
            }
            let ty = air.inst(phi).ty;
            let nothing = undef_of(air, ty);
            let through: Vec<(V, usize)> = ways
                .iter()
                .zip(&on_way)
                .map(|(&(from, way_to), &way)| {
                    let brought = incoming.iter().find(|(_, pred)| *pred == from && way_to == to).map(|&(value, _)| value);
                    (brought.unwrap_or(nothing), way)
                })
                .collect();
            let passed = air.new_inst(ty, Op::Phi(through));
            air.blocks[meeting].phis.push(passed);
            let mut kept: Vec<(V, usize)> = incoming.into_iter().filter(|(_, pred)| !before[*pred]).collect();
            kept.push((V::Inst(passed), senders[goal]));
            air.inst_mut(phi).op = Op::Phi(kept);
        }
    }

    // (the trial: every block behind the cut reads what it uses from the thread's memory, once)
    if through_memory {
        let mut read_in: HashMap<(usize, u32), u32> = HashMap::new();
        let mut fronts: HashMap<usize, Vec<u32>> = HashMap::new();
        let mut ends: HashMap<usize, Vec<u32>> = HashMap::new();
        let all = air.blocks.len();
        for block in 0..all {
            if block < count && (before[block] || order.place[block] == usize::MAX) {
                continue;
            }
            let ids = air.blocks[block].body.clone();
            let mut wanted: Vec<u32> = Vec::new();
            for &id in &ids {
                for_each_op_val(&air.inst(id).op, |value| {
                    if let V::Inst(read) = value
                        && slots.contains_key(&read)
                    {
                        wanted.push(read);
                    }
                });
            }
            if let Some(Term::CondBr(V::Inst(read), ..)) | Some(Term::RetVal(V::Inst(read))) = air.blocks[block].term
                && slots.contains_key(&read)
            {
                wanted.push(read);
            }
            for read in wanted {
                if !read_in.contains_key(&(block, read)) {
                    let (slot, ty) = slots[&read];
                    let load = air.new_inst(ty, Op::Load { ptr: slot, align_log2: 2, volatile: false });
                    fronts.entry(block).or_default().push(load);
                    read_in.insert((block, read), load);
                }
            }
            let renamed = |value: V| match value {
                V::Inst(id) => read_in.get(&(block, id)).map_or(value, |&load| V::Inst(load)),
                other => other,
            };
            for id in ids {
                let mut op = air.inst(id).op.clone();
                map_op_vals(&mut op, renamed);
                air.inst_mut(id).op = op;
            }
            air.blocks[block].term = match air.blocks[block].term {
                Some(Term::CondBr(value, on_yes, on_no)) => Some(Term::CondBr(renamed(value), on_yes, on_no)),
                Some(Term::RetVal(value)) => Some(Term::RetVal(renamed(value))),
                term => term,
            };
        }
        // What a join behind the cut takes from a block behind the cut is read at that block's end.
        for block in 0..all {
            if block < count && (before[block] || order.place[block] == usize::MAX) {
                continue;
            }
            let phis = air.blocks[block].phis.clone();
            for phi in phis {
                let Op::Phi(mut incoming) = air.inst(phi).op.clone() else { continue };
                for (value, pred) in incoming.iter_mut() {
                    let behind = *pred >= count || !before[*pred];
                    if behind
                        && let V::Inst(read) = *value
                        && let Some(&(slot, ty)) = slots.get(&read)
                    {
                        let load = *read_in.entry((*pred, read)).or_insert_with(|| {
                            let load = air.new_inst(ty, Op::Load { ptr: slot, align_log2: 2, volatile: false });
                            ends.entry(*pred).or_default().push(load);
                            load
                        });
                        *value = V::Inst(load);
                    }
                }
                air.inst_mut(phi).op = Op::Phi(incoming);
            }
        }
        for (block, mut loads) in fronts {
            loads.extend(air.blocks[block].body.iter().copied());
            air.blocks[block].body = loads;
        }
        for (block, loads) in ends {
            air.blocks[block].body.extend(loads);
        }
    }
    // Behind the cut every read of a carried value reads the meeting block's join.
    let renamed = |value: V| match value {
        V::Inst(id) => carried_as.get(&id).map_or(value, |&phi| V::Inst(phi)),
        other => other,
    };
    for block in 0..count {
        if before[block] || order.place[block] == usize::MAX {
            continue;
        }
        let ids = air.blocks[block].body.clone();
        for id in ids {
            let mut op = air.inst(id).op.clone();
            map_op_vals(&mut op, renamed);
            air.inst_mut(id).op = op;
        }
        air.blocks[block].term = match air.blocks[block].term {
            Some(Term::CondBr(value, on_yes, on_no)) => Some(Term::CondBr(renamed(value), on_yes, on_no)),
            Some(Term::RetVal(value)) => Some(Term::RetVal(renamed(value))),
            term => term,
        };
        let phis = air.blocks[block].phis.clone();
        for phi in phis {
            let Op::Phi(mut incoming) = air.inst(phi).op.clone() else { continue };
            for (value, pred) in incoming.iter_mut() {
                if *pred < count && !before[*pred] {
                    *value = renamed(*value);
                }
            }
            air.inst_mut(phi).op = Op::Phi(incoming);
        }
    }

    // The ways are led into the meeting block.
    for (&(from, to), &way) in ways.iter().zip(&on_way) {
        air.blocks[way].term = Some(Term::Br(meeting));
        air.blocks[from].term = match air.blocks[from].term {
            Some(Term::Br(_)) => Some(Term::Br(way)),
            Some(Term::CondBr(value, on_yes, on_no)) => Some(Term::CondBr(value, if on_yes == to { way } else { on_yes }, if on_no == to { way } else { on_no })),
            term => term,
        };
    }

    // The group's memory: a row for each place and one nobody reads, a word a host wave.
    let rows = words.len() as i64 + 1;
    let row_ty = air.array((rows * WAVES) as u32, i32_ty);
    let V::Const(nothing_yet) = air.c_undef(row_ty) else { says!("meet: gives up at 11"); return Round::GaveUp };
    let memory = air.add_global("meet", row_ty, 3, Some(nothing_yet), true, 2);
    let word_ptr = air.ptr(i32_ty, 3);
    let waves = air.c_i32(WAVES as i32);
    let five = air.c_i32(5);
    let one = air.c_i32(1);
    let below = 36u8;
    let mut word_at = |air: &mut AirModule, into: &mut Vec<u32>, row: V, wave: V| {
        let base = air.new_inst(i32_ty, Op::Bin { op: BinOp::Mul, a: row, b: waves, fast_math: 0 });
        let index = air.new_inst(i32_ty, Op::Bin { op: BinOp::Add, a: V::Inst(base), b: wave, fast_math: 0 });
        let address = air.new_inst(word_ptr, Op::Gep { inbounds: false, pointee: row_ty, ptr: memory, indices: vec![zero, V::Inst(index)] });
        into.extend([base, index, address]);
        V::Inst(address)
    };
    let wave_of = |air: &mut AirModule, into: &mut Vec<u32>, other_half: bool| {
        let wave = air.new_inst(i32_ty, Op::Bin { op: BinOp::LShr, a: thread, b: five, fast_math: 0 });
        into.push(wave);
        let mut wave = V::Inst(wave);
        if other_half {
            let other = air.new_inst(i32_ty, Op::Bin { op: BinOp::Xor, a: wave, b: one, fast_math: 0 });
            into.push(other);
            wave = V::Inst(other);
        }
        let fits = air.new_inst(i1_ty, Op::Cmp { pred: below, a: wave, b: waves });
        let kept = air.new_inst(i32_ty, Op::Select { cond: V::Inst(fits), t: wave, f: zero });
        into.extend([fits, kept]);
        V::Inst(kept)
    };
    // At the start: the rows cleared, and the group waits once.
    let mut start: Vec<u32> = Vec::new();
    // Both halves' words, so a half that is not in the group reads as not there.
    for other_half in [false, true] {
        let wave = wave_of(air, &mut start, other_half);
        for row in 0..words.len() {
            let row = air.c_i32(row as i32);
            let address = word_at(air, &mut start, row, wave);
            start.push(air.new_inst(void, Op::Store { ptr: address, val: zero, align_log2: 2, volatile: false }));
        }
    }
    // The group waits, and what it stored in its memory is there for all of it.
    let wait = {
        let func = air.declare_fn("air.wg.barrier", void, vec![i32_ty; 2], 2);
        let args = vec![air.c_i32(GROUP_MEMORY), one];
        super::bitcode::Inst { ty: void, op: Op::Call { func, args } }
    };
    start.push(air.new_inst(wait.ty, wait.op.clone()));
    let thread_at = air.blocks[0].body.iter().position(|&id| id == thread_id).unwrap_or(thread_at);
    let tail = air.blocks[0].body.split_off(thread_at + 1);
    air.blocks[0].body.extend(start);
    air.blocks[0].body.extend(tail);

    // The meeting: store, wait, read the other half's.
    let mut body: Vec<u32> = Vec::new();
    let places_count = air.c_i32(words.len() as i32);
    let wave = wave_of(air, &mut body, false);
    for (at, &(of, _)) in words.iter().enumerate() {
        let place = &places[of];
        // The goal of the place's block is its number among the cut blocks.
        let goal = air.c_i32(cut_blocks.iter().position(|&block| block == place.block).unwrap_or(0) as i32);
        let this_row = air.c_i32(at as i32);
        let here = air.new_inst(i1_ty, Op::Cmp { pred: EQUAL, a: V::Inst(goal_phi), b: goal });
        let row = air.new_inst(i32_ty, Op::Select { cond: V::Inst(here), t: this_row, f: places_count });
        body.extend([here, row]);
        let address = word_at(air, &mut body, V::Inst(row), wave);
        body.push(air.new_inst(void, Op::Store { ptr: address, val: V::Inst(mine_phis[at]), align_log2: 2, volatile: false }));
    }
    // (a trial for the clock: the meeting without its wait)
    if std::env::var_os("HAYT_TRIAL_MEET_NO_WAIT").is_none() {
        body.push(air.new_inst(wait.ty, wait.op.clone()));
    }
    let other_wave = wave_of(air, &mut body, true);
    let mut others: Vec<u32> = Vec::new();
    for at in 0..words.len() {
        let this_row = air.c_i32(at as i32);
        let address = word_at(air, &mut body, this_row, other_wave);
        let other = air.new_inst(i32_ty, Op::Load { ptr: address, align_log2: 2, volatile: false });
        body.push(other);
        others.push(other);
    }
    // Sent on.
    let mut tests: Vec<u32> = Vec::new();
    for (goal, &sender) in senders.iter().enumerate() {
        if goal + 1 == goals.len() {
            air.blocks[sender].term = Some(Term::Br(goals[goal]));
        } else {
            let this = air.c_i32(goal as i32);
            let test = air.new_inst(i1_ty, Op::Cmp { pred: EQUAL, a: V::Inst(goal_phi), b: this });
            tests.push(test);
            if sender == meeting {
                body.push(test);
            } else {
                air.blocks[sender].body.push(test);
            }
            air.blocks[sender].term = Some(Term::CondBr(V::Inst(test), goals[goal], senders[goal + 1]));
        }
    }
    air.blocks[meeting].body = body;

    // The wave's two words take the other half's.
    // A control for the trials: the other half's word is wrong, so the results must be too.
    if std::env::var("HAYT_TRIAL_MEET").is_ok_and(|how| how == "wrong") {
        let all = air.c_i32(-1);
        for other in others.iter_mut() {
            let wrong = air.new_inst(i32_ty, Op::Bin { op: BinOp::Or, a: V::Inst(*other), b: all, fast_math: 0 });
            air.blocks[meeting].body.push(wrong);
            *other = wrong;
        }
    }
    let (mut masks, mut firsts) = (0, 0);
    let sixty_three = air.c_i32(63);
    let thirty_two = air.c_i32(32);
    for (at, place) in places.iter().enumerate() {
        let word = words.iter().position(|&(of, _)| of == at).unwrap_or(0);
        match place.kind {
            Kind::Mask { low, high } => {
                if let Some(low) = low
                    && let Op::Select { t, .. } = &mut air.inst_mut(low).op
                {
                    *t = V::Inst(others[word]);
                }
                if let Some(high) = high
                    && let Op::Select { f, .. } = &mut air.inst_mut(high).op
                {
                    *f = V::Inst(others[word]);
                }
                masks += 1;
            }
            Kind::First => {
                // The upper half takes the lower half's first lane, where that half is at the place.
                let in_wave = air.new_inst(i32_ty, Op::Bin { op: BinOp::And, a: thread, b: sixty_three, fast_math: 0 });
                let upper_here = air.new_inst(i1_ty, Op::Cmp { pred: AT_LEAST, a: V::Inst(in_wave), b: thirty_two });
                let lower_there = air.new_inst(i1_ty, Op::Cmp { pred: UNEQUAL, a: V::Inst(others[word + 1]), b: zero });
                let take = air.new_inst(i1_ty, Op::Bin { op: BinOp::And, a: V::Inst(upper_here), b: V::Inst(lower_there), fast_math: 0 });
                let fixed = air.new_inst(i32_ty, Op::Select { cond: V::Inst(take), t: V::Inst(others[word]), f: V::Inst(mine_phis[word]) });
                air.blocks[meeting].body.extend([in_wave, upper_here, lower_there, take, fixed]);
                done.insert(place.ballot);
                firsts += 1;
                // Behind the cut the answer is read as the meeting block's join of it.
                let Some(&join) = carried_as.get(&place.ballot) else { continue };
                let renamed = |value: V| if value == V::Inst(join) { V::Inst(fixed) } else { value };
                for block in 0..air.blocks.len() {
                    let ids = air.blocks[block].body.clone();
                    for id in ids {
                        let mut op = air.inst(id).op.clone();
                        map_op_vals(&mut op, renamed);
                        air.inst_mut(id).op = op;
                    }
                    air.blocks[block].term = match air.blocks[block].term {
                        Some(Term::CondBr(value, on_yes, on_no)) => Some(Term::CondBr(renamed(value), on_yes, on_no)),
                        Some(Term::RetVal(value)) => Some(Term::RetVal(renamed(value))),
                        term => term,
                    };
                    let phis = air.blocks[block].phis.clone();
                    for phi in phis {
                        let Op::Phi(mut incoming) = air.inst(phi).op.clone() else { continue };
                        incoming.iter_mut().for_each(|(value, _)| *value = renamed(*value));
                        air.inst_mut(phi).op = Op::Phi(incoming);
                    }
                }
            }
        }
    }
    let _ = TypeDef::Void;

    // Every block after the blocks on all ways to it.
    let order = Order::of(air);
    let mut new_order = order.blocks.clone();
    let reached: HashSet<usize> = new_order.iter().copied().collect();
    new_order.extend((0..air.blocks.len()).filter(|block| !reached.contains(block)));
    air.reorder_blocks(&new_order);
    Round::Met(masks, firsts)
}
