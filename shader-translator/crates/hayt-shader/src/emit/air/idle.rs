//! What a lane does for nothing goes behind the lane's own mask (`Options::group_alike`).
//!
//! A program whose skips were left out (`emit::walk`) has every lane walk the code they went
//! round: its memory and its textures are guarded by the lane's mask, its arithmetic is not, and
//! what it reckons ends in a `select` on the mask. A lane outside the mask then reckons for
//! nothing, on the way to the group barriers it has to reach.
//!
//! Here, for a mask `c` (an `i1` the program uses often), the program is read once more as a lane
//! with `c` false meets it:
//!
//! * what a value is then: `select c, a, b` is `b`, `and c, x` is false, a branch on false goes one
//!   way, a join takes what the ways still open bring;
//! * what the lane still has to do: every instruction that acts (a store, an atomic, a write, a
//!   barrier, a question to the wave, which counts the lanes that ask) in a block it still
//!   reaches, every branch it still decides, and what those read.
//!
//! Everything else in the blocks behind `c` is skipped by such a lane: a run of it in a block
//! becomes `if c { run }`, and a value of the run that is used after it is joined with what the
//! value is with `c` false (or with nothing, where no such lane reads it). A lane with `c` true
//! runs what it ran before; a lane with `c` false runs every instruction that acts, with the same
//! values, in the same order. No barrier and no question to the wave moves.

use std::collections::{HashMap, HashSet};

use super::bitcode::{AirModule, BinOp, Op, Term, V};
use super::opt::{for_each_op_val, map_op_vals};

/// The fewest uses that make a mask worth a look, and the most masks looked at.
const FEWEST_USES: usize = 6;
const MOST_MASKS: usize = 48;
/// The least a run must weigh to get a branch of its own.
const LEAST_WEIGHT: usize = 24;

fn knob(name: &str, usual: usize) -> usize {
    std::env::var(name).ok().and_then(|value| value.parse().ok()).unwrap_or(usual)
}

pub(super) fn name_of(air: &AirModule, id: u32) -> Option<&str> {
    match &air.inst(id).op {
        Op::Call { func, .. } => Some(air.funcs()[*func as usize].name.as_str()),
        _ => None,
    }
}

/// An instruction that changes nothing and asks no other lane: left out, nobody can tell.
fn only_reads(air: &AirModule, id: u32) -> bool {
    match &air.inst(id).op {
        Op::Bin { .. }
        | Op::Cast { .. }
        | Op::Cmp { .. }
        | Op::Select { .. }
        | Op::ExtractElement { .. }
        | Op::InsertElement { .. }
        | Op::ExtractValue { .. }
        | Op::InsertValue { .. }
        | Op::Gep { .. } => true,
        Op::Load { volatile, .. } => !volatile,
        Op::Call { .. } => {
            let name = name_of(air, id).unwrap_or("");
            [
                "air.fma.",
                "air.fast_",
                "air.popcount.",
                "air.ctz.",
                "air.clz.",
                "air.reverse_bits.",
                "air.sample_texture_",
                "air.sample_compare_",
                "air.gather_texture_",
                "air.read_texture_",
                "air.get_width_texture_",
                "air.get_height_texture_",
                "air.get_num_mip_levels_texture_",
                "air.is_null_texture_",
            ]
            .iter()
            .any(|kind| name.starts_with(kind))
        }
        _ => false,
    }
}

fn weight(air: &AirModule, id: u32) -> usize {
    match &air.inst(id).op {
        Op::Call { .. } if name_of(air, id).is_some_and(|name| name.contains("texture")) => 24,
        Op::Call { .. } => 4,
        Op::Load { ptr, .. } if air.ptr_space(*ptr) == Some(1) => 6,
        Op::Gep { .. } | Op::Cast { .. } | Op::ExtractElement { .. } => 0,
        _ => 1,
    }
}

pub(super) fn ways_on(term: Option<Term>) -> Vec<usize> {
    match term {
        Some(Term::Br(to)) => vec![to],
        Some(Term::CondBr(_, yes, no)) if yes == no => vec![yes],
        Some(Term::CondBr(_, yes, no)) => vec![yes, no],
        _ => Vec::new(),
    }
}

/// The order of the blocks, each after the blocks before it but for a loop's way back; the
/// place of each in it; and the block next above each (itself for the first).
pub(super) struct Order {
    pub(super) blocks: Vec<usize>,
    pub(super) place: Vec<usize>,
    pub(super) above: Vec<usize>,
    pub(super) from: Vec<Vec<usize>>,
}

impl Order {
    pub(super) fn of(air: &AirModule) -> Self {
        let count = air.blocks.len();
        let mut seen = vec![false; count];
        let mut after = Vec::with_capacity(count);
        let mut stack = vec![(0usize, 0usize)];
        seen[0] = true;
        while let Some(top) = stack.last_mut() {
            let (block, next) = *top;
            let ways = ways_on(air.blocks[block].term);
            if next < ways.len() {
                top.1 += 1;
                if !seen[ways[next]] {
                    seen[ways[next]] = true;
                    stack.push((ways[next], 0));
                }
            } else {
                after.push(block);
                stack.pop();
            }
        }
        after.reverse();
        let blocks = after;
        let mut place = vec![usize::MAX; count];
        blocks.iter().enumerate().for_each(|(at, &block)| place[block] = at);
        let mut from = vec![Vec::new(); count];
        for &block in &blocks {
            ways_on(air.blocks[block].term).into_iter().for_each(|to| from[to].push(block));
        }
        let mut above = vec![usize::MAX; count];
        above[0] = 0;
        let mut changed = true;
        while changed {
            changed = false;
            for &block in &blocks[1..] {
                let mut new = usize::MAX;
                for &pred in &from[block] {
                    if above[pred] == usize::MAX {
                        continue;
                    }
                    new = if new == usize::MAX { pred } else { Self::meet(&above, &place, new, pred) };
                }
                if new != above[block] {
                    above[block] = new;
                    changed = true;
                }
            }
        }
        Self { blocks, place, above, from }
    }

    fn meet(above: &[usize], place: &[usize], mut a: usize, mut b: usize) -> usize {
        while a != b {
            while place[a] > place[b] {
                a = above[a];
            }
            while place[b] > place[a] {
                b = above[b];
            }
        }
        a
    }

    /// Whether every way to `b` goes through `a`.
    pub(super) fn is_above(&self, a: usize, mut b: usize) -> bool {
        if self.place[a] == usize::MAX || self.place[b] == usize::MAX {
            return false;
        }
        loop {
            if a == b {
                return true;
            }
            if b == 0 {
                return false;
            }
            b = self.above[b];
        }
    }
}

/// The program as a lane with the mask false meets it.
struct Without {
    /// What a value then is, where that is another value or a constant.
    is: HashMap<u32, V>,
    /// The instructions such a lane still has to run.
    runs: HashSet<u32>,
    /// The blocks behind the mask that such a lane still reaches.
    reached: Vec<bool>,
    /// The blocks behind the mask (the mask's own block is not among them).
    behind: Vec<bool>,
}

fn read_without(air: &mut AirModule, order: &Order, mask: u32, at: (usize, usize)) -> Without {
    // `at`: the mask's block, and where in its body the code behind the mask begins.
    let count = air.blocks.len();
    let (home, home_start) = at;
    let behind: Vec<bool> = (0..count).map(|block| block != home && order.is_above(home, block)).collect();
    let no = air.c_i1(false);
    let yes = air.c_i1(true);
    let mut is: HashMap<u32, V> = HashMap::new();
    is.insert(mask, no);
    let as_it_is = |is: &HashMap<u32, V>, value: V| match value {
        V::Inst(id) => is.get(&id).copied().unwrap_or(value),
        other => other,
    };
    let same = |a: V, b: V| a == b;
    // Which ways a reached block still goes on.
    let ways_still = |air: &AirModule, is: &HashMap<u32, V>, block: usize| -> Vec<usize> {
        match air.blocks[block].term {
            Some(Term::CondBr(decides, on_yes, on_no)) if on_yes != on_no => {
                let decides = as_it_is(is, decides);
                if same(decides, no) {
                    vec![on_no]
                } else if same(decides, yes) {
                    vec![on_yes]
                } else {
                    vec![on_yes, on_no]
                }
            }
            term => ways_on(term),
        }
    };
    let mut made_in: HashMap<u32, usize> = HashMap::new();
    for (block, held) in air.blocks.iter().enumerate() {
        held.phis.iter().chain(&held.body).for_each(|&id| {
            made_in.insert(id, block);
        });
    }
    let mut reached = vec![false; count];
    for &block in &order.blocks {
        let in_reach = block == home || behind[block];
        if !in_reach {
            continue;
        }
        // Reached from a block before it; a way back alone reaches nothing new.
        let comes: Vec<usize> = order.from[block]
            .iter()
            .copied()
            .filter(|&pred| {
                let open = pred == home || (behind[pred] && reached[pred]);
                open && order.place[pred] < order.place[block] && ways_still(air, &is, pred).contains(&block)
            })
            .collect();
        if block != home {
            reached[block] = !comes.is_empty();
            if !reached[block] {
                continue;
            }
            // A join takes what the open ways bring, if they all bring one value made above it.
            let has_way_back = order.from[block].iter().any(|&pred| order.place[pred] >= order.place[block]);
            if !has_way_back {
                for &phi in &air.blocks[block].phis {
                    let Op::Phi(incoming) = &air.inst(phi).op else { continue };
                    let mut brought = incoming.iter().filter(|(_, pred)| comes.contains(pred)).map(|(value, _)| as_it_is(&is, *value));
                    let Some(first) = brought.next() else { continue };
                    if !brought.all(|other| same(other, first)) {
                        continue;
                    }
                    let made_above = match first {
                        V::Inst(other) => made_in.get(&other).is_some_and(|&there| there != block && order.is_above(there, block)),
                        _ => true,
                    };
                    if made_above {
                        is.insert(phi, first);
                    }
                }
            }
        }
        let body = &air.blocks[block].body;
        let start = if block == home { home_start } else { 0 };
        for &id in &body[start..] {
            let now = match &air.inst(id).op {
                Op::Select { cond, t, f } => {
                    let cond = as_it_is(&is, *cond);
                    if same(cond, no) {
                        Some(as_it_is(&is, *f))
                    } else if same(cond, yes) {
                        Some(as_it_is(&is, *t))
                    } else {
                        let (t, f) = (as_it_is(&is, *t), as_it_is(&is, *f));
                        same(t, f).then_some(t)
                    }
                }
                Op::Bin { op: BinOp::And, a, b, .. } if air.value_ty(V::Inst(id)) == air.value_ty(no) => {
                    let (a, b) = (as_it_is(&is, *a), as_it_is(&is, *b));
                    if same(a, no) || same(b, no) {
                        Some(no)
                    } else if same(a, yes) {
                        Some(b)
                    } else if same(b, yes) {
                        Some(a)
                    } else {
                        None
                    }
                }
                Op::Bin { op: BinOp::Or, a, b, .. } if air.value_ty(V::Inst(id)) == air.value_ty(no) => {
                    let (a, b) = (as_it_is(&is, *a), as_it_is(&is, *b));
                    if same(a, yes) || same(b, yes) {
                        Some(yes)
                    } else if same(a, no) {
                        Some(b)
                    } else if same(b, no) {
                        Some(a)
                    } else {
                        None
                    }
                }
                Op::Bin { op: BinOp::Xor, a, b, .. } if air.value_ty(V::Inst(id)) == air.value_ty(no) => {
                    let (a, b) = (as_it_is(&is, *a), as_it_is(&is, *b));
                    let known = |value: V| if same(value, no) { Some(false) } else if same(value, yes) { Some(true) } else { None };
                    match (known(a), known(b)) {
                        (Some(a), Some(b)) => Some(if a != b { yes } else { no }),
                        (Some(false), None) => Some(b),
                        (None, Some(false)) => Some(a),
                        _ => None,
                    }
                }
                _ => None,
            };
            if let Some(now) = now {
                is.insert(id, now);
            }
        }
    }

    // What such a lane still has to run: from what acts, back to what that reads.
    let mut runs: HashSet<u32> = HashSet::new();
    let mut todo: Vec<u32> = Vec::new();
    let read = |runs: &mut HashSet<u32>, todo: &mut Vec<u32>, value: V| {
        if let V::Inst(id) = as_it_is(&is, value)
            && runs.insert(id)
        {
            todo.push(id);
        }
    };
    for block in 0..count {
        let in_reach = behind[block] || block == home;
        if in_reach && block != home && !reached[block] {
            continue;
        }
        let start = if block == home { home_start } else { 0 };
        if !in_reach {
            // Before the mask, or beside it: as it was.
            for &id in air.blocks[block].phis.iter().chain(&air.blocks[block].body) {
                if runs.insert(id) {
                    todo.push(id);
                }
            }
        } else {
            if block == home {
                for &id in air.blocks[block].phis.iter().chain(&air.blocks[block].body[..start]) {
                    if runs.insert(id) {
                        todo.push(id);
                    }
                }
            }
            for &id in &air.blocks[block].body[start..] {
                if !only_reads(air, id) && runs.insert(id) {
                    todo.push(id);
                }
            }
        }
        match air.blocks[block].term {
            Some(Term::CondBr(decides, on_yes, on_no)) if on_yes != on_no => read(&mut runs, &mut todo, decides),
            Some(Term::RetVal(value)) => read(&mut runs, &mut todo, value),
            _ => {}
        }
    }
    let mut block_of_join: HashMap<u32, usize> = HashMap::new();
    for block in 0..count {
        air.blocks[block].phis.iter().for_each(|&phi| {
            block_of_join.insert(phi, block);
        });
    }
    while let Some(id) = todo.pop() {
        let op = air.inst(id).op.clone();
        match &op {
            Op::Phi(incoming) => {
                // Only what a way such a lane takes brings. A join outside the reach takes all.
                let block = block_of_join.get(&id).copied();
                for (value, pred) in incoming {
                    let open = match block {
                        Some(block) if behind[block] => {
                            (*pred == home || (behind[*pred] && reached[*pred])) && ways_still(air, &is, *pred).contains(&block)
                        }
                        _ => true,
                    };
                    if open {
                        read(&mut runs, &mut todo, *value);
                    }
                }
            }
            other => for_each_op_val(other, |value| read(&mut runs, &mut todo, value)),
        }
    }
    Without { is, runs, reached, behind }
}

/// One mask: the runs a lane without it skips get their branch. True if something changed.
fn guard_the_runs_of(air: &mut AirModule, mask: u32) -> bool {
    let order = Order::of(air);
    let Some(home) = (0..air.blocks.len()).find(|&block| air.blocks[block].body.contains(&mask) || air.blocks[block].phis.contains(&mask)) else {
        return false;
    };
    if order.place[home] == usize::MAX {
        return false;
    }
    // A mask that is a join stands before the whole body of its block.
    let home_start = air.blocks[home].body.iter().position(|&id| id == mask).map_or(0, |place| place + 1);
    let without = read_without(air, &order, mask, (home, home_start));

    struct Run {
        block: usize,
        ids: Vec<u32>,
    }
    // Per block: the new order of its body, in pieces: plain instructions and runs.
    enum Piece {
        Plain(Vec<u32>),
        Guarded(usize),
    }
    let mut runs_found: Vec<Run> = Vec::new();
    let mut new_bodies: HashMap<usize, Vec<Piece>> = HashMap::new();
    for block in 0..air.blocks.len() {
        let in_reach = (without.behind[block] && without.reached[block]) || block == home;
        if !in_reach || order.place[block] == usize::MAX {
            continue;
        }
        let start = if block == home { home_start } else { 0 };
        let body = air.blocks[block].body.clone();
        let mut pieces: Vec<Piece> = vec![Piece::Plain(body[..start].to_vec())];
        let mut plain: Vec<u32> = Vec::new();
        let mut run: Vec<u32> = Vec::new();
        let mut in_run: HashSet<u32> = HashSet::new();
        let mut any = false;
        let close = |plain: &mut Vec<u32>, run: &mut Vec<u32>, in_run: &mut HashSet<u32>, pieces: &mut Vec<Piece>, runs_found: &mut Vec<Run>, any: &mut bool, air: &AirModule| {
            pieces.push(Piece::Plain(std::mem::take(plain)));
            let heavy = run.iter().map(|&id| weight(air, id)).sum::<usize>() >= knob("HAYT_IDLE_WEIGHT", LEAST_WEIGHT);
            if heavy {
                runs_found.push(Run { block, ids: std::mem::take(run) });
                pieces.push(Piece::Guarded(runs_found.len() - 1));
                *any = true;
            } else {
                pieces.push(Piece::Plain(std::mem::take(run)));
            }
            in_run.clear();
        };
        for &id in &body[start..] {
            if !without.runs.contains(&id) && only_reads(air, id) {
                run.push(id);
                in_run.insert(id);
                continue;
            }
            // It still runs. Before the run if it reads nothing of it and only reads; else the
            // run ends here.
            let mut reads_the_run = false;
            for_each_op_val(&air.inst(id).op, |value| {
                if let V::Inst(read) = value {
                    reads_the_run |= in_run.contains(&read);
                }
            });
            if run.is_empty() || (only_reads(air, id) && !reads_the_run) {
                plain.push(id);
            } else {
                close(&mut plain, &mut run, &mut in_run, &mut pieces, &mut runs_found, &mut any, air);
                plain.push(id);
            }
        }
        close(&mut plain, &mut run, &mut in_run, &mut pieces, &mut runs_found, &mut any, air);
        if any {
            new_bodies.insert(block, pieces);
        }
    }
    if runs_found.is_empty() {
        return false;
    }

    // Which run each skipped instruction is in.
    let mut run_of: HashMap<u32, usize> = HashMap::new();
    for (run, found) in runs_found.iter().enumerate() {
        found.ids.iter().for_each(|&id| {
            run_of.insert(id, run);
        });
    }
    // Which of them are used outside their run.
    let mut used_outside: HashSet<u32> = HashSet::new();
    for block in 0..air.blocks.len() {
        for &user in air.blocks[block].phis.iter().chain(&air.blocks[block].body) {
            let users_run = run_of.get(&user).copied();
            for_each_op_val(&air.inst(user).op, |value| {
                if let V::Inst(read) = value
                    && let Some(&run) = run_of.get(&read)
                    && users_run != Some(run)
                {
                    used_outside.insert(read);
                }
            });
        }
        match air.blocks[block].term {
            Some(Term::CondBr(V::Inst(read), ..)) | Some(Term::RetVal(V::Inst(read))) if run_of.contains_key(&read) => {
                used_outside.insert(read);
            }
            _ => {}
        }
    }

    // Build the blocks. The joins of the values first get nothing for the way round; that is
    // filled in when all joins are known.
    let mask_value = V::Inst(mask);
    let mut join_of: HashMap<u32, u32> = HashMap::new();
    let mut round_of: HashMap<u32, usize> = HashMap::new();
    let mut inside_of: HashMap<u32, usize> = HashMap::new();
    let mut last_of: HashMap<usize, usize> = HashMap::new();
    let mut blocks_with_new_bodies: Vec<usize> = new_bodies.keys().copied().collect();
    blocks_with_new_bodies.sort_unstable();
    for block in blocks_with_new_bodies {
        let pieces = new_bodies.remove(&block).unwrap_or_default();
        let term = air.blocks[block].term;
        let mut now = block;
        let mut body: Vec<u32> = Vec::new();
        for piece in pieces {
            match piece {
                Piece::Plain(ids) => body.extend(ids),
                Piece::Guarded(run) => {
                    let inside = air.add_block_after(now);
                    let after = air.add_block_after(now);
                    air.blocks[now].body = std::mem::take(&mut body);
                    air.blocks[now].term = Some(Term::CondBr(mask_value, inside, after));
                    air.blocks[inside].body = runs_found[run].ids.clone();
                    air.blocks[inside].term = Some(Term::Br(after));
                    for &id in &runs_found[run].ids {
                        if used_outside.contains(&id) {
                            let ty = air.inst(id).ty;
                            let join = air.new_inst(ty, Op::Phi(Vec::new()));
                            air.blocks[after].phis.push(join);
                            join_of.insert(id, join);
                            round_of.insert(id, now);
                            inside_of.insert(id, inside);
                        }
                    }
                    now = after;
                }
            }
        }
        air.blocks[now].body = body;
        air.blocks[now].term = term;
        if now != block {
            last_of.insert(block, now);
        }
    }

    // Every use outside its run reads the join; the joins of the blocks after a split block take
    // its last piece as the block they come from.
    let new_joins: HashSet<u32> = join_of.values().copied().collect();
    for id in 0..air.insts_len() as u32 {
        if new_joins.contains(&id) {
            continue;
        }
        let users_run = run_of.get(&id).copied();
        let mut op = air.inst(id).op.clone();
        let mut changed = false;
        if let Op::Phi(incoming) = &mut op {
            for (_, pred) in incoming.iter_mut() {
                if let Some(&last) = last_of.get(pred) {
                    *pred = last;
                    changed = true;
                }
            }
        }
        map_op_vals(&mut op, |value| {
            if let V::Inst(read) = value
                && let Some(&join) = join_of.get(&read)
                && run_of.get(&read).copied() != users_run
            {
                changed = true;
                return V::Inst(join);
            }
            value
        });
        if changed {
            air.inst_mut(id).op = op;
        }
    }
    for block in 0..air.blocks.len() {
        let new = match air.blocks[block].term {
            Some(Term::CondBr(V::Inst(read), on_yes, on_no)) => join_of.get(&read).map(|&join| Term::CondBr(V::Inst(join), on_yes, on_no)),
            Some(Term::RetVal(V::Inst(read))) => join_of.get(&read).map(|&join| Term::RetVal(V::Inst(join))),
            _ => None,
        };
        if let Some(new) = new {
            air.blocks[block].term = Some(new);
        }
    }
    // The way round brings what the value is without the mask, where a lane still reads it.
    let ids: Vec<u32> = join_of.keys().copied().collect();
    for id in ids {
        let join = join_of[&id];
        let ty = air.inst(id).ty;
        let round = match without.is.get(&id).copied() {
            Some(V::Inst(other)) => match join_of.get(&other) {
                Some(&others_join) if run_of.get(&other) != run_of.get(&id) => V::Inst(others_join),
                Some(_) => air.c_undef(ty),
                None if run_of.contains_key(&other) => air.c_undef(ty),
                None => V::Inst(other),
            },
            Some(other) => other,
            None => air.c_undef(ty),
        };
        air.inst_mut(join).op = Op::Phi(vec![(V::Inst(id), inside_of[&id]), (round, round_of[&id])]);
    }
    true
}

/// Behind a branch that a mask sent this way the mask is true, and so is every mask it was made
/// of with `and`: their uses there become the constant. What is left of a `select` or a branch on
/// it is for the compiler of the GPU to fold.
fn hold_the_masks_true_behind_their_branches(air: &mut AirModule) {
    let order = Order::of(air);
    let count = air.blocks.len();
    let yes = air.c_i1(true);
    let no = air.c_i1(false);
    let i1 = air.value_ty(yes);
    // For every block, the masks its one way in proves: (the mask, whether true).
    let mut proven: Vec<Vec<(u32, bool)>> = vec![Vec::new(); count];
    for block in 0..count {
        let Some(Term::CondBr(V::Inst(mask), on_yes, on_no)) = air.blocks[block].term else { continue };
        if on_yes == on_no || order.place[block] == usize::MAX {
            continue;
        }
        if order.from[on_yes].len() == 1 {
            // True: so are the parts of an `and`.
            let mut todo = vec![mask];
            while let Some(part) = todo.pop() {
                if proven[on_yes].len() >= 64 {
                    break;
                }
                proven[on_yes].push((part, true));
                match &air.inst(part).op {
                    Op::Bin { op: BinOp::And, a, b, .. } if Some(air.inst(part).ty) == i1 => {
                        for side in [*a, *b] {
                            if let V::Inst(side) = side {
                                todo.push(side);
                            }
                        }
                    }
                    Op::Select { cond: V::Inst(cond), t: V::Inst(t), f } if Some(air.inst(part).ty) == i1 && *f == no => {
                        todo.push(*cond);
                        todo.push(*t);
                    }
                    _ => {}
                }
            }
        }
        if order.from[on_no].len() == 1 {
            proven[on_no].push((mask, false));
        }
    }
    // Down the blocks: a block holds what its own way in proves and what the block above holds.
    let mut held: Vec<HashMap<u32, bool>> = vec![HashMap::new(); count];
    for &block in &order.blocks {
        let mut now = if block == 0 { HashMap::new() } else { held[order.above[block]].clone() };
        proven[block].iter().for_each(|&(mask, how)| {
            now.insert(mask, how);
        });
        held[block] = now;
    }
    for block in 0..count {
        if held[block].is_empty() || order.place[block] == usize::MAX {
            continue;
        }
        let known = &held[block];
        let ids: Vec<u32> = air.blocks[block].body.clone();
        for id in ids {
            let mut op = air.inst(id).op.clone();
            let mut changed = false;
            map_op_vals(&mut op, |value| match value {
                V::Inst(read) if known.contains_key(&read) => {
                    changed = true;
                    if known[&read] { yes } else { no }
                }
                other => other,
            });
            if changed {
                air.inst_mut(id).op = op;
            }
        }
        if let Some(Term::CondBr(V::Inst(read), on_yes, on_no)) = air.blocks[block].term
            && let Some(&how) = known.get(&read)
        {
            air.blocks[block].term = Some(Term::CondBr(if how { yes } else { no }, on_yes, on_no));
        }
        // What this block brings to a join after it.
        for to in ways_on(air.blocks[block].term) {
            let phis = air.blocks[to].phis.clone();
            for phi in phis {
                let Op::Phi(mut incoming) = air.inst(phi).op.clone() else { continue };
                let mut changed = false;
                for (value, pred) in incoming.iter_mut() {
                    if *pred == block
                        && let V::Inst(read) = *value
                        && let Some(&how) = known.get(&read)
                    {
                        *value = if how { yes } else { no };
                        changed = true;
                    }
                }
                if changed {
                    air.inst_mut(phi).op = Op::Phi(incoming);
                }
            }
        }
    }
}

/// The first value that is read where it is not made on every way there, for the trials.
pub(super) fn first_read_too_early(air: &AirModule) -> Option<String> {
    let order = Order::of(air);
    let mut made: HashMap<u32, (usize, usize)> = HashMap::new();
    for (block, held) in air.blocks.iter().enumerate() {
        held.phis.iter().for_each(|&id| {
            made.insert(id, (block, 0));
        });
        held.body.iter().enumerate().for_each(|(place, &id)| {
            made.insert(id, (block, place + 1));
        });
    }
    let reads_well = |value: V, block: usize, place: usize| match value {
        V::Inst(read) => match made.get(&read) {
            Some(&(home, at)) => (home == block && at < place) || (home != block && order.is_above(home, block)),
            None => false,
        },
        _ => true,
    };
    for (block, held) in air.blocks.iter().enumerate() {
        if order.place[block] == usize::MAX {
            continue;
        }
        for &phi in &held.phis {
            let Op::Phi(incoming) = &air.inst(phi).op else { continue };
            for &(value, pred) in incoming {
                if !reads_well(value, pred, usize::MAX) {
                    return Some(format!("join {phi} in block {block} takes {value:?} from block {pred}"));
                }
            }
            let mut preds: Vec<usize> = incoming.iter().map(|&(_, pred)| pred).collect();
            let mut from = order.from[block].clone();
            preds.sort_unstable();
            from.sort_unstable();
            from.dedup();
            if preds != from {
                return Some(format!("join {phi} in block {block} names blocks {preds:?}, the ways in are {from:?}"));
            }
        }
        for (place, &id) in held.body.iter().enumerate() {
            let mut bad = None;
            for_each_op_val(&air.inst(id).op, |value| {
                if !reads_well(value, block, place + 1) {
                    bad = Some(value);
                }
            });
            if let Some(bad) = bad {
                return Some(format!("{id} in block {block} at {place} reads {bad:?}, made at {:?}", if let V::Inst(read) = bad { made.get(&read).copied() } else { None }));
            }
        }
    }
    None
}

/// See the module notes. Only for programs with group barriers: those walk.
pub(super) fn guard_what_a_lane_leaves_alone(air: &mut AirModule) {
    let has_barrier = air
        .blocks
        .iter()
        .flat_map(|block| &block.body)
        .any(|&id| name_of(air, id) == Some("air.wg.barrier"));
    if !has_barrier {
        return;
    }
    let no = air.c_i1(false);
    let i1 = air.value_ty(no);
    // The masks: the i1 values that selects, branches and other masks hang on most.
    let mut uses: HashMap<u32, usize> = HashMap::new();
    let mut count = |value: V, uses: &mut HashMap<u32, usize>| {
        if let V::Inst(id) = value {
            *uses.entry(id).or_default() += 1;
        }
    };
    for block in &air.blocks {
        for &id in &block.body {
            match &air.inst(id).op {
                Op::Select { cond, .. } => count(*cond, &mut uses),
                Op::Bin { op: BinOp::And, a, b, .. } if air.value_ty(V::Inst(id)) == i1 => {
                    count(*a, &mut uses);
                    count(*b, &mut uses);
                }
                _ => {}
            }
        }
        if let Some(Term::CondBr(decides, ..)) = block.term {
            count(decides, &mut uses);
        }
    }
    let mut masks: Vec<(u32, usize)> = uses.into_iter().filter(|&(id, uses)| uses >= knob("HAYT_IDLE_USES", FEWEST_USES) && air.value_ty(V::Inst(id)) == i1).collect();
    masks.sort_unstable_by_key(|&(id, uses)| (std::cmp::Reverse(uses), id));
    masks.truncate(knob("HAYT_IDLE_MASKS", MOST_MASKS));
    if std::env::var_os("HAYT_IDLE_CHECK").is_some() {
        eprintln!("idle: {} masks", masks.len());
    }
    let mut changed = false;
    let checks = std::env::var_os("HAYT_IDLE_CHECK").is_some();
    if checks && let Some(early) = first_read_too_early(air) {
        panic!("before the pass: {early}");
    }
    for (mask, _) in masks {
        // The new blocks take their places at once: a block split once more must find its
        // earlier pieces behind it.
        if guard_the_runs_of(air, mask) {
            air.finalize_block_order();
            changed = true;
        }
        if checks && let Some(early) = first_read_too_early(air) {
            panic!("after mask {mask}: {early}");
        }
    }
    let _ = changed;
    if std::env::var_os("HAYT_TRIAL_NO_TRUE").is_none() {
        hold_the_masks_true_behind_their_branches(air);
    }
    if checks && let Some(early) = first_read_too_early(air) {
        panic!("after the masks were held true: {early}");
    }
}

/// A trial: nothing but its own memory lives across a group barrier that every thread passes.
/// Each number that is made before such a barrier and read after it is stored in the thread's
/// own memory before it and loaded again after it. The same results.
pub(super) fn keep_in_own_memory_over_the_barriers(air: &mut AirModule) {
    use super::bitcode::TypeDef;
    let i32_ty = air.i32();
    let one = air.c_i32(1);
    let mut slot_of: HashMap<u32, V> = HashMap::new();
    let mut done: HashSet<u32> = HashSet::new();
    let (mut stored, mut loaded) = (0usize, 0usize);
    loop {
        let order = Order::of(air);
        let ends: Vec<usize> = (0..air.blocks.len()).filter(|&block| matches!(air.blocks[block].term, Some(Term::Ret) | Some(Term::RetVal(_)))).collect();
        let [end] = ends.as_slice() else { return };
        // The next barrier, in the order of the blocks, in a block every thread passes and no loop holds.
        let mut next = None;
        'find: for &block in &order.blocks {
            if !order.is_above(block, *end) || order.from[block].iter().any(|&pred| order.place[pred] >= order.place[block]) {
                continue;
            }
            for (place, &id) in air.blocks[block].body.iter().enumerate() {
                if name_of(air, id) == Some("air.wg.barrier") && !done.contains(&id) {
                    next = Some((block, place, id));
                    break 'find;
                }
            }
        }
        let Some((block, place, barrier)) = next else { break };
        done.insert(barrier);
        // Made before the barrier: in a block above, or earlier in this one.
        let mut before: HashSet<u32> = HashSet::new();
        for (other, held) in air.blocks.iter().enumerate() {
            if other != block && order.is_above(other, block) {
                before.extend(held.phis.iter().chain(&held.body).copied());
            }
        }
        before.extend(air.blocks[block].phis.iter().copied());
        before.extend(air.blocks[block].body[..place].iter().copied());
        // Read after it: later in this block, in a block below, or brought from there to a join.
        let below: Vec<bool> = (0..air.blocks.len()).map(|other| other != block && order.is_above(block, other)).collect();
        let mut read_after: Vec<u32> = Vec::new();
        let mut seen: HashSet<u32> = HashSet::new();
        let mut note = |value: V, read_after: &mut Vec<u32>| {
            if let V::Inst(read) = value
                && before.contains(&read)
                && seen.insert(read)
            {
                read_after.push(read);
            }
        };
        for &id in &air.blocks[block].body[place + 1..] {
            for_each_op_val(&air.inst(id).op, |value| note(value, &mut read_after));
        }
        if let Some(Term::CondBr(value, ..)) | Some(Term::RetVal(value)) = air.blocks[block].term {
            note(value, &mut read_after);
        }
        for other in 0..air.blocks.len() {
            for &phi in &air.blocks[other].phis {
                if let Op::Phi(incoming) = &air.inst(phi).op {
                    for &(value, pred) in incoming {
                        if pred == block || below[pred] {
                            note(value, &mut read_after);
                        }
                    }
                }
            }
            if !below[other] {
                continue;
            }
            for &id in &air.blocks[other].body {
                for_each_op_val(&air.inst(id).op, |value| note(value, &mut read_after));
            }
            if let Some(Term::CondBr(value, ..)) | Some(Term::RetVal(value)) = air.blocks[other].term {
                note(value, &mut read_after);
            }
        }
        // Numbers only: an address or a handle stays as it is.
        let is_number = |air: &AirModule, ty| {
            let plain = |ty| matches!(air.type_def(ty), TypeDef::Int(8 | 16 | 32 | 64) | TypeDef::Float | TypeDef::Half);
            match air.type_def(ty) {
                TypeDef::Vector(_, of) => plain(*of),
                _ => plain(ty),
            }
        };
        let mut new_of: HashMap<u32, u32> = HashMap::new();
        let mut stores: Vec<u32> = Vec::new();
        let mut loads: Vec<u32> = Vec::new();
        for id in read_after {
            let ty = air.inst(id).ty;
            if !is_number(air, ty) || matches!(air.inst(id).op, Op::Alloca { .. }) {
                continue;
            }
            let slot = match slot_of.get(&id) {
                Some(&slot) => slot,
                None => {
                    let address = air.ptr(ty, 0);
                    let slot = air.emit_front(0, address, Op::Alloca { value_ty: ty, size_ty: i32_ty, size: one, align_log2: 2 });
                    let void = air.void();
                    stores.push(air.new_inst(void, Op::Store { ptr: slot, val: V::Inst(id), align_log2: 2, volatile: false }));
                    stored += 1;
                    slot
                }
            };
            let again = air.new_inst(ty, Op::Load { ptr: slot, align_log2: 2, volatile: false });
            slot_of.insert(again, slot);
            loads.push(again);
            new_of.insert(id, again);
            loaded += 1;
        }
        // The alloca at the front moved the places of block 0 by one each.
        let place = air.blocks[block].body.iter().position(|&id| id == barrier).unwrap_or(place);
        let rename = |value: V| match value {
            V::Inst(read) => new_of.get(&read).map_or(value, |&again| V::Inst(again)),
            other => other,
        };
        let after: Vec<u32> = air.blocks[block].body[place + 1..].to_vec();
        let mut users: Vec<u32> = after.clone();
        for other in 0..air.blocks.len() {
            if below[other] {
                users.extend(air.blocks[other].body.iter().copied());
            }
        }
        for id in users {
            let mut op = air.inst(id).op.clone();
            map_op_vals(&mut op, rename);
            air.inst_mut(id).op = op;
        }
        for other in 0..air.blocks.len() {
            if other == block || below[other] {
                let new = match air.blocks[other].term {
                    Some(Term::CondBr(value, on_yes, on_no)) => Some(Term::CondBr(rename(value), on_yes, on_no)),
                    Some(Term::RetVal(value)) => Some(Term::RetVal(rename(value))),
                    term => term,
                };
                air.blocks[other].term = new;
            }
            let phis = air.blocks[other].phis.clone();
            for phi in phis {
                let Op::Phi(mut incoming) = air.inst(phi).op.clone() else { continue };
                for (value, pred) in incoming.iter_mut() {
                    if *pred == block || below[*pred] {
                        *value = rename(*value);
                    }
                }
                air.inst_mut(phi).op = Op::Phi(incoming);
            }
        }
        let mut body = air.blocks[block].body[..place].to_vec();
        body.extend(stores);
        body.push(barrier);
        body.extend(loads);
        body.extend(after);
        air.blocks[block].body = body;
    }
    eprintln!("own memory over the barriers: {} barriers, {stored} numbers stored, {loaded} loads", done.len());
    if std::env::var_os("HAYT_IDLE_CHECK").is_some()
        && let Some(early) = first_read_too_early(air)
    {
        panic!("after the numbers went to own memory: {early}");
    }
}
