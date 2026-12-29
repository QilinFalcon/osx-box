//! Per-lane candidate and hit reads for lowered ray queries
//! (`Options::ray_own_lanes`, `HAYT_RAY_OWN_LANES=1`).
//!
//! Hardware ray-query lanes can intersect different instances concurrently and
//! do not traverse a console-memory BVH. This pass marks candidate first-lane
//! reads and dynamic scalar loads as per-lane, folds loads masked behind the
//! opposing branch arm into query field reads, and replaces per-lane reads of
//! the traced structure header's root pointer with the sentinel `1`.

use std::collections::{BTreeSet, HashMap};

use crate::RootType;
use crate::gfx10::{Fields, Operand};
use crate::ir::sites::Query;
use crate::ir::{Inst, Program, Reg, Value};
use crate::native::RootParam;
use crate::resource::Resources;

pub(super) fn candidates(p: &Program, queries: &[Query], res: &mut Resources) {
    let own: BTreeSet<usize> =
        queries.iter().filter_map(|q| q.candidates.as_ref()).flat_map(|c| c.own.iter().copied()).collect();
    for (b, block) in p.blocks.iter().enumerate() {
        for (i, inst) in block.insts.iter().enumerate() {
            if !own.contains(&inst.machine.offset) {
                continue;
            }
            if inst.name() == "v_readfirstlane_b32" {
                res.waterfall.reads.extend(inst.writes.iter().map(|w| w.1));
            } else if res.scalar.iter().any(|(site, a)| *site == (b, i) && a.dynamic.is_some())
                && !res.waterfall.loads.contains(&(b, i))
            {
                res.waterfall.loads.push((b, i));
            }
        }
    }
}

pub(super) fn fields(queries: &mut [Query]) {
    for query in queries {
        query.fields.append(&mut query.behind);
        if let Some(c) = &mut query.candidates {
            c.fields.append(&mut c.behind);
        }
    }
}

pub(super) fn roots(p: &Program, layout: &[RootParam], res: &Resources, views: &[(u8, u32)]) -> Vec<usize> {
    let mut bases: BTreeSet<Value> = BTreeSet::new();
    for &((b, i), a) in &res.scalar {
        let Some(rp) = layout.get(a.param).filter(|rp| rp.root == RootType::Table && a.dynamic.is_none()) else {
            continue;
        };
        for view in views.iter().filter(|v| v.0 == rp.slot && v.1 >= a.offset / 4) {
            if let Some(w) = p.blocks[b].insts[i].writes.get((view.1 - a.offset / 4) as usize) {
                bases.insert(w.1);
            }
        }
    }
    let insts = || p.blocks.iter().flat_map(|b| &b.insts);
    let made: HashMap<Value, &Inst> = insts().flat_map(|i| i.writes.iter().map(move |w| (w.1, i))).collect();
    let step = |x: Value, name: &str, constant: Option<Operand>| {
        let inst = made.get(&x).filter(|i| i.name() == name)?;
        let src = match &inst.fields {
            Fields::Valu(v) => &v.src[..],
            Fields::Sop { src, .. } => &src[..],
            _ => return None,
        };
        if constant.is_some_and(|c| !src.contains(&c)) {
            return None;
        }
        src.iter().find_map(|o| match *o {
            Operand::Scalar { code, .. } => inst.read(Reg::S(code)),
            _ => None,
        })
    };
    let base = |inst: &Inst| {
        let Fields::Flat { addr: Some(Operand::Vector { reg, .. }), offset: 0, .. } = inst.fields else {
            return None;
        };
        let at_48 = step(inst.read(Reg::V(reg))?, "v_mov_b32", None)?;
        let header = step(at_48, "s_or_b32", Some(Operand::Const(128 + 48)))?;
        step(header, "s_and_b32", Some(Operand::Literal(!0xFF)))
    };
    insts()
        .filter(|i| i.name() == "global_load_dword" && base(i).is_some_and(|v| bases.contains(&v)))
        .map(|i| i.machine.offset)
        .collect()
}
