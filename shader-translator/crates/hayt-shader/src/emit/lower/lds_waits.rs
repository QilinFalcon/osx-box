//! Fewer group barriers around LDS for one-wave64 compute groups
//! ([`Mac::lds_waits`], `emit::Options::lds_waits`, `HAYT_LDS_WAITS=1`).
//!
//! Commutative integer atomics without return values produce identical LDS
//! results in any order. Starting from a conservative barrier set (before
//! every LDS access and at block exits where all threads converge), [`search`]
//! removes barriers from innermost loops outward as long as every remaining
//! non-commutative LDS hazard and UAV ordering relation is preserved.

use super::*;

type At = (usize, usize);

/// Access class: `None` = no LDS, `Some(MIXED)` = read/write or non-commutative,
/// `Some(k)` = commutative no-return integer atomic of kind `k`.
type Did = Option<u8>;
const MIXED: u8 = 0;

/// Bail out if the search cost (`places * blocks`) exceeds this bound.
const MOST_VISITS: usize = 1 << 18;

#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Lds {
    read: Did,
    written: Did,
}

fn both(a: Did, b: Did) -> Did {
    match (a, b) {
        (None, x) | (x, None) => x,
        (Some(x), Some(y)) => Some(if x == y { x } else { MIXED }),
    }
}

fn shows(done: Did, next: Did) -> bool {
    done.is_some() && next.is_some() && (done != next || next == Some(MIXED))
}

impl Lds {
    fn and(self, o: Lds) -> Lds {
        Lds { read: both(self.read, o.read), written: both(self.written, o.written) }
    }
    fn stale(self, next: Lds) -> bool {
        shows(self.written, next.read)
    }
    fn early(self, next: Lds) -> bool {
        shows(self.read, next.written)
    }
}

fn access(inst: &Inst) -> Option<Lds> {
    let name = inst.name();
    let Fields::Ds { gds, .. } = inst.fields else { return None };
    if name.starts_with("ds_swizzle") || name.contains("permute") {
        return None;
    }
    let of = |k| Some(Lds { read: Some(k), written: Some(k) });
    match name {
        _ if gds => of(MIXED),
        "ds_add_u32" | "ds_sub_u32" => of(1),
        "ds_min_i32" => of(2),
        "ds_max_i32" => of(3),
        "ds_min_u32" => of(4),
        "ds_max_u32" => of(5),
        "ds_and_b32" => of(6),
        "ds_or_b32" => of(7),
        "ds_xor_b32" => of(8),
        _ if name.starts_with("ds_write") => Some(Lds { read: None, written: Some(MIXED) }),
        _ if name.starts_with("ds_read") => Some(Lds { read: Some(MIXED), written: None }),
        _ => of(MIXED),
    }
}

struct Order<'a> {
    p: &'a Program,
    step: &'a [bool],
    order: Vec<usize>,
    uses: Vec<Vec<(usize, Option<Lds>)>>,
    divergent: Lds,
}

impl Order<'_> {
    fn kept(&self, at: &Set<At>) -> bool {
        let mut out = vec![Lds::default(); self.p.blocks.len()];
        loop {
            let mut changed = false;
            for &b in &self.order {
                let block = &self.p.blocks[b];
                let mut since = block.preds.iter().fold(Lds::default(), |a, &q| a.and(out[q]));
                for &(i, used) in &self.uses[b] {
                    if used.is_none() || at.contains(&(b, i)) {
                        since = Lds::default();
                    }
                    let Some(used) = used else { continue };
                    if since.stale(used) || self.step[b] && since.early(used) {
                        return false;
                    }
                    since = since.and(used);
                }
                if at.contains(&(b, block.insts.len())) {
                    since = Lds::default();
                }
                if self.step[b]
                    && (since.stale(self.divergent) || since.early(self.divergent))
                    && block.exit.successors().iter().any(|&s| !self.step[s])
                {
                    return false;
                }
                let since = out[b].and(since);
                changed |= std::mem::replace(&mut out[b], since) != since;
            }
            if !changed {
                return true;
            }
        }
    }
}

/// Returns a lower-cost barrier set preserving LDS and UAV ordering, or `had`.
pub(super) fn fewer(x: &Parts, lockstep: Option<&super::super::lockstep::Plan>, had: Set<At>) -> Set<At> {
    if !x.mac.lds_waits || had.is_empty() {
        return had;
    }
    let step = in_step_with(x.p, x.st, lockstep);
    let Some(at) = search(x.p, &step, &had) else { return had };
    let uavs = |at: &Set<At>| uav_order::analyze_with(x.p, x.st, x.native, x.res, at, lockstep);
    if uav_order::applies(x) && uavs(&at) != uavs(&had) {
        return had;
    }
    at
}

/// Finds a lower-cost barrier placement within `step` blocks that preserves ordering.
pub(crate) fn search(p: &Program, step: &[bool], had: &Set<At>) -> Option<Set<At>> {
    let n = p.blocks.len();
    let mut uses = Vec::with_capacity(n);
    let mut divergent = Lds::default();
    for (b, block) in p.blocks.iter().enumerate() {
        let of = |inst: &Inst| match access(inst) {
            Some(used) => Some(Some(used)),
            None => (inst.name() == "s_barrier").then_some(None),
        };
        let used: Vec<_> = block.insts.iter().enumerate().filter_map(|(i, inst)| Some((i, of(inst)?))).collect();
        let sections = super::super::wave::sections(p, b);
        if used.iter().any(|(i, _)| sections.iter().any(|(&start, s)| (start + 1..s.end).contains(i))) {
            return None;
        }
        if !step[b] {
            divergent = used.iter().filter_map(|u| u.1).fold(divergent, Lds::and);
        }
        uses.push(used);
    }
    let order = crate::ir::reverse_postorder(&p.blocks);
    let depth = depths(p, &order);
    let mut places: Vec<At> = Vec::new();
    for &b in order.iter().filter(|&&b| step[b]) {
        places.extend(uses[b].iter().filter(|u| u.1.is_some()).map(|u| (b, u.0)));
        if !p.blocks[b].exit.successors().is_empty() {
            places.push((b, p.blocks[b].insts.len()));
        }
    }
    if places.len().saturating_mul(order.len()) > MOST_VISITS {
        return None;
    }
    let rules = Order { p, step, order, uses, divergent };
    let mut at: Set<At> = places.iter().copied().collect();
    if !rules.kept(&at) {
        return None;
    }
    places.sort_by_key(|&(b, _)| std::cmp::Reverse(depth[b]));
    for level in places.chunk_by(|a, b| depth[a.0] == depth[b.0]) {
        let without: Set<At> = at.iter().copied().filter(|place| !level.contains(place)).collect();
        if rules.kept(&without) {
            at = without;
            continue;
        }
        for place in level {
            at.remove(place);
            if !rules.kept(&at) {
                at.insert(*place);
            }
        }
    }
    let cost = |at: &Set<At>| at.iter().map(|&(b, _)| 8u64.pow(depth[b].min(8))).sum::<u64>();
    (cost(&at) < cost(had)).then_some(at)
}

fn depths(p: &Program, order: &[usize]) -> Vec<u32> {
    let n = p.blocks.len();
    let mut index = vec![usize::MAX; n];
    for (i, &b) in order.iter().enumerate() {
        index[b] = i;
    }
    let idom = crate::ir::idoms(&p.blocks, order, &index);
    let dominates = |head: usize, mut b: usize| {
        while index[b] > index[head] {
            b = idom[b];
        }
        b == head
    };
    let mut depth = vec![0; n];
    for &head in order {
        let mut work: Vec<usize> =
            p.blocks[head].preds.iter().copied().filter(|&q| index[q] != usize::MAX && dominates(head, q)).collect();
        if work.is_empty() {
            continue;
        }
        let mut inside = vec![false; n];
        inside[head] = true;
        while let Some(b) = work.pop() {
            if !std::mem::replace(&mut inside[b], true) {
                work.extend(p.blocks[b].preds.iter().copied().filter(|&q| index[q] != usize::MAX));
            }
        }
        for (depth, _) in depth.iter_mut().zip(&inside).filter(|(_, inside)| **inside) {
            *depth += 1;
        }
    }
    depth
}
