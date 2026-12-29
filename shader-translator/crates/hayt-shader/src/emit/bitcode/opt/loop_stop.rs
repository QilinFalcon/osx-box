//! Opt-in (`HAYT_NO_LOOP_DISCARD=1`, `emit::Options::no_loop_discard`): replace
//! loop-limit abort discards in color-only pixel shaders with zero output stores.
//!
//! Lowering bounds every loop with a trip counter whose abort path discards in a
//! pixel shader. On Apple TBDR GPUs, any pixel shader containing a discard disables
//! early hidden-surface rejection before fragment execution. When a pixel shader has
//! no other discards and only writes color targets (no depth, stencil, or coverage),
//! rewriting the abort block to store zero to each declared color output preserves
//! identical results for every terminating loop while restoring early-Z.

use std::collections::BTreeMap;

use super::super::{Const, Module, Op, Ty, TypeDef, V};

impl Module {
    /// Counts reachable calls to functions whose names start with `name`.
    #[cfg(test)]
    pub(crate) fn calls_to(&self, name: &str) -> usize {
        let reached = self.reached();
        self.blocks
            .iter()
            .zip(&reached)
            .filter(|(_, r)| **r)
            .flat_map(|(b, _)| &b.body)
            .filter(|&&i| match &self.insts[i as usize].op {
                Op::Call(f, _) => self.funcs[*f as usize].name.starts_with(name),
                _ => false,
            })
            .count()
    }

    /// Replaces the lone `dx.op.discard` in the loop-abort block `stop` with zero
    /// stores to every statically-indexed color output when no other discard exists.
    pub(crate) fn stop_without_discard(&mut self, stop: usize) -> bool {
        let reached = self.reached();
        let called = |i: u32| match &self.insts[i as usize].op {
            Op::Call(f, args) => Some((self.funcs[*f as usize].name.as_str(), args)),
            _ => None,
        };
        let all = || {
            self.blocks
                .iter()
                .enumerate()
                .filter(|(b, _)| reached[*b])
                .flat_map(|(b, blk)| blk.body.iter().map(move |&i| (b, i)))
        };
        let is_discard =
            |i: u32| called(i).is_some_and(|(name, _)| name.starts_with("dx.op.discard"));
        if !reached[stop]
            || !matches!(self.blocks[stop].body[..], [i] if is_discard(i))
            || all().any(|(b, i)| b != stop && is_discard(i))
        {
            return false;
        }
        let mut stores: BTreeMap<(i64, i64, i64), (V, Vec<V>, Ty)> = BTreeMap::new();
        for (_, i) in all() {
            let Op::Call(f, args) = &self.insts[i as usize].op else {
                continue;
            };
            if !self.funcs[*f as usize].name.starts_with("dx.op.storeOutput.") {
                continue;
            }
            let [_, id, row, column, value] = args[..] else {
                return false;
            };
            let (Some(a), Some(b), Some(c)) = (
                self.int_value(id),
                self.int_value(row),
                self.int_value(column),
            ) else {
                return false;
            };
            stores.insert((a, b, c), (V::Func(*f), args.clone(), self.type_of(value)));
        }
        let mut made = Vec::new();
        for (f, args, ty) in stores.into_values() {
            let zero = match self.types[ty.0 as usize] {
                TypeDef::Int(_) => Const::Int(0),
                TypeDef::Float => Const::Float(0),
                _ => return false,
            };
            made.push((f, args, self.constant(ty, zero)));
        }
        self.blocks[stop].body.clear();
        for (f, mut args, zero) in made {
            args[4] = zero;
            self.call(stop, f, args);
        }
        true
    }
}
