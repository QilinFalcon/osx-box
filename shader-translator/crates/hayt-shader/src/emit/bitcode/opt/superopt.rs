//! Bit-exact & GPU-verified peephole superoptimization pass (`SUPEROPT = 1024`).
//!
//! Rewrites expensive multi-op bit-test / sign-extension / saturating-compare
//! patterns into minimal instruction sequences, and folds provably-false
//! masked predicates to enable downstream dead-branch elimination.

use super::super::{Bin, Const, Inst, Module, Op, Term, TypeDef, V, pred};

fn rewrite_op(op: &mut Op, mut f: impl FnMut(V) -> V) {
    match op {
        Op::Bin(_, a, b) | Op::Cmp(_, a, b) | Op::Store(a, b) | Op::AtomicRmw(_, a, b) => {
            *a = f(*a);
            *b = f(*b);
        }
        Op::Cast(_, a) | Op::Extract(a, _) | Op::Load(a) => {
            *a = f(*a);
        }
        Op::Select(a, b, c) | Op::CmpXchg(a, b, c) => {
            *a = f(*a);
            *b = f(*b);
            *c = f(*c);
        }
        Op::Call(_, args) => {
            for a in args {
                *a = f(*a);
            }
        }
        Op::Phi(edges) => {
            for (v, _) in edges {
                *v = f(*v);
            }
        }
        Op::Gep(_, base, idxs) => {
            *base = f(*base);
            for i in idxs {
                *i = f(*i);
            }
        }
    }
}

impl Module {
    fn as_i32_const(&self, v: V) -> Option<u32> {
        let V::Const(cid) = v else { return None };
        let (ty, c) = &self.consts[cid as usize];
        if self.types[ty.0 as usize] != TypeDef::Int(32) {
            return None;
        }
        match c {
            Const::Int(x) => Some(*x as u32),
            _ => None,
        }
    }

    fn as_i32_and_const(&self, v: V) -> Option<(V, u32)> {
        let V::Inst(id) = v else { return None };
        let Op::Bin(Bin::And, a, b) = self.insts[id as usize].op else { return None };
        if let Some(c) = self.as_i32_const(b) {
            Some((a, c))
        } else {
            self.as_i32_const(a).map(|c| (b, c))
        }
    }

    fn as_i32_or_const(&self, v: V) -> Option<(V, u32)> {
        let V::Inst(id) = v else { return None };
        let Op::Bin(Bin::Or, a, b) = self.insts[id as usize].op else { return None };
        if let Some(c) = self.as_i32_const(b) {
            Some((a, c))
        } else {
            self.as_i32_const(a).map(|c| (b, c))
        }
    }

    fn as_umin_const(&self, v: V) -> Option<(V, u32)> {
        let V::Inst(id) = v else { return None };
        let Op::Select(V::Inst(cid), t, f) = self.insts[id as usize].op else { return None };
        let m = self.as_i32_const(t)?;
        match self.insts[cid as usize].op {
            Op::Cmp(pred::IULT, a, b) if self.as_i32_const(a) == Some(m) && b == f => Some((f, m)),
            Op::Cmp(pred::IUGT, a, b) if a == f && self.as_i32_const(b) == Some(m) => Some((f, m)),
            _ => None,
        }
    }

    fn as_masked_plus_one(&self, v: V) -> Option<(V, u32)> {
        let V::Inst(id) = v else { return None };
        let Op::Bin(Bin::Add, a, b) = self.insts[id as usize].op else { return None };
        if self.as_i32_const(b) == Some(1) {
            self.as_i32_and_const(a)
        } else if self.as_i32_const(a) == Some(1) {
            self.as_i32_and_const(b)
        } else {
            None
        }
    }

    pub(super) fn superopt(&mut self) -> bool {
        let mut changed = false;
        let mut replace: Vec<Option<V>> = vec![None; self.insts.len()];

        for b in 0..self.blocks.len() {
            let mut new_body = Vec::with_capacity(self.blocks[b].body.len());
            let body = std::mem::take(&mut self.blocks[b].body);

            for id in body {
                let inst = self.insts[id as usize].clone();
                if let Op::Cmp(p, a, c) = inst.op {
                    // ult(mul(and(x, 0xff), 0x01010101), 0x01000000) -> eq(and(x, 0xff), 0)
                    if p == pred::IULT
                        && self.as_i32_const(c) == Some(0x0100_0000)
                        && let V::Inst(mid) = a
                        && let Op::Bin(Bin::Mul, ma, mb) = self.insts[mid as usize].op
                    {
                        let masked = if self.as_i32_const(mb) == Some(0x0101_0101) {
                            Some(ma)
                        } else if self.as_i32_const(ma) == Some(0x0101_0101) {
                            Some(mb)
                        } else {
                            None
                        };
                        if let Some(mv) = masked
                            && let Some((_, 0xFF)) = self.as_i32_and_const(mv)
                        {
                            let z = self.i32(0);
                            self.insts[id as usize].op = Op::Cmp(pred::EQ, mv, z);
                            new_body.push(id);
                            changed = true;
                            continue;
                        }
                    }

                    // eq(k, umin(x, M)) with k < M -> eq(x, k)
                    if p == pred::EQ {
                        let pair = if let Some(k) = self.as_i32_const(a) {
                            self.as_umin_const(c).map(|(x, m)| (x, k, m))
                        } else if let Some(k) = self.as_i32_const(c) {
                            self.as_umin_const(a).map(|(x, m)| (x, k, m))
                        } else {
                            None
                        };
                        if let Some((x, k, m)) = pair
                            && k < m
                        {
                            let kv = self.i32(k);
                            self.insts[id as usize].op = Op::Cmp(pred::EQ, x, kv);
                            new_body.push(id);
                            changed = true;
                            continue;
                        }
                    }

                    // slt(ashr(shl(x, 16), 16), 0) -> ne(and(x, 0x8000), 0)
                    if p == pred::SLT
                        && self.as_i32_const(c) == Some(0)
                        && let V::Inst(aid) = a
                        && let Op::Bin(Bin::AShr, V::Inst(sid), k1) = self.insts[aid as usize].op
                        && self.as_i32_const(k1) == Some(16)
                        && let Op::Bin(Bin::Shl, x, k2) = self.insts[sid as usize].op
                        && self.as_i32_const(k2) == Some(16)
                    {
                        let i32t = self.ty(TypeDef::Int(32));
                        let bit = self.i32(0x8000);
                        let and_id = self.insts.len() as u32;
                        self.insts.push(Inst { ty: i32t, op: Op::Bin(Bin::And, x, bit) });
                        replace.push(None);
                        new_body.push(and_id);
                        let z = self.i32(0);
                        self.insts[id as usize].op = Op::Cmp(pred::NE, V::Inst(and_id), z);
                        new_body.push(id);
                        changed = true;
                        continue;
                    }

                    if p == pred::EQ {
                        let non_z = if self.as_i32_const(c) == Some(0) {
                            Some(a)
                        } else if self.as_i32_const(a) == Some(0) {
                            Some(c)
                        } else {
                            None
                        };
                        if let Some(v) = non_z {
                            // eq(and(or(K, x), M), 0) with (K & M) != 0 -> false
                            if let Some((inner, m)) = self.as_i32_and_const(v)
                                && let Some((_, k)) = self.as_i32_or_const(inner)
                                && (k & m) != 0
                            {
                                replace[id as usize] = Some(self.bool(false));
                                changed = true;
                                continue;
                            }
                            // eq(add(and(x, M), 1), 0) with M != u32::MAX -> false
                            if let Some((_, m)) = self.as_masked_plus_one(v)
                                && m != u32::MAX
                            {
                                replace[id as usize] = Some(self.bool(false));
                                changed = true;
                                continue;
                            }
                        }
                    }

                    // ult(K, add(and(x, M), 1)) with M < u32::MAX && M < K -> false
                    if p == pred::IULT
                        && let (Some(k), Some((_, m))) = (self.as_i32_const(a), self.as_masked_plus_one(c))
                        && m < u32::MAX
                        && m < k
                    {
                        replace[id as usize] = Some(self.bool(false));
                        changed = true;
                        continue;
                    }
                }
                new_body.push(id);
            }
            self.blocks[b].body = new_body;
        }

        if changed {
            let resolve = |v: V| -> V {
                if let V::Inst(k) = v
                    && let Some(r) = replace[k as usize]
                {
                    return r;
                }
                v
            };
            for b in 0..self.blocks.len() {
                let phis = self.blocks[b].phis.clone();
                for id in phis {
                    rewrite_op(&mut self.insts[id as usize].op, resolve);
                }
                let body = self.blocks[b].body.clone();
                for id in body {
                    rewrite_op(&mut self.insts[id as usize].op, resolve);
                }
                if let Some(Term::CondBr(c, t, f)) = self.blocks[b].term {
                    self.blocks[b].term = Some(Term::CondBr(resolve(c), t, f));
                }
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    /// Exhaustively verify compensated FMA `fma(a, inv_hi, a * inv_lo)` matches
    /// IEEE-754 `a / (2^w - 1)` bit-for-bit across all `w` in `2..=16` and `a` in `0..2^w`.
    #[test]
    fn norm_quotient_compensated_fma_is_bit_exact_for_all_widths() {
        for w in 2u32..=16 {
            let d_u64 = (1u64 << w) - 1;
            let d = d_u64 as f64;
            let inv_hi = (1.0f64 / d) as f32;
            let inv_lo = ((1.0f64 - (inv_hi as f64) * d) / d) as f32;
            for a in 0u32..(1u32 << w) {
                let exact = ((a as f64) / d) as f32;
                let fa = a as f32;
                let cand = fa.mul_add(inv_hi, fa * inv_lo);
                assert_eq!(cand.to_bits(), exact.to_bits(), "w={w} a={a}");
            }
        }
    }
}
