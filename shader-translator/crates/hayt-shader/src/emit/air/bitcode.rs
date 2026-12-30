//! Pure-Rust LLVM `VERSION=2` AIR 2.7 bitcode serializer.
//!
//! Emits minimal, unabbreviated AIR 2.7 bitcode (with `STRTAB_BLOCK` VBR8
//! literal blob abbreviation) verified against both `/opt/homebrew/opt/llvm/bin/llvm-dis`
//! and Apple Metal (`newLibraryWithData:` + `newComputePipelineStateWithFunction:`).
//! Uses typed pointers (`TYPE_CODE_POINTER = 8`) matching Apple's Metal AIR 2.7 loader.

use std::collections::HashMap;

pub(crate) const AIR_TRIPLE: &str = "air64_v27-apple-macosx15.0.0";
pub(crate) const AIR_DATALAYOUT: &str = "e-p:64:64:64-i1:8:8-i8:8:8-i16:16:16-i32:32:32-i64:64:64-f32:32:32-f64:64:64-v16:16:16-v24:32:32-v32:32:32-v48:64:64-v64:64:64-v96:128:128-v128:128:128-v192:256:256-v256:256:256-v512:512:512-v1024:1024:1024-n8:16:32";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Ty(pub u32);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum TypeDef {
    Void,
    Int(u32),
    Half,
    Float,
    Vector(u32, Ty),
    Array(u32, Ty),
    Ptr(Ty, u32),
    OpaqueStruct(String),
    AnonStruct(Vec<Ty>),
    Func(Ty, Vec<Ty>),
    Metadata,
    Label,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum V {
    Arg(u32),
    Global(u32),
    Func(u32),
    Const(u32),
    Inst(u32),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[allow(dead_code)]
pub(crate) enum Const {
    Int(i64),
    Float(u32),
    Half(u16),
    Undef,
    Zero,
    Aggregate(Vec<u32>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum BinOp {
    Add = 0,
    Sub = 1,
    Mul = 2,
    UDiv = 3,
    SDiv = 4,
    URem = 5,
    SRem = 6,
    Shl = 7,
    LShr = 8,
    AShr = 9,
    And = 10,
    Or = 11,
    Xor = 12,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CastOp {
    Trunc = 0,
    ZExt = 1,
    SExt = 2,
    FpToUi = 3,
    FpToSi = 4,
    UiToFp = 5,
    SiToFp = 6,
    FpTrunc = 7,
    FpExt = 8,
    PtrToInt = 9,
    IntToPtr = 10,
    Bitcast = 11,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RmwOp {
    Xchg = 0,
    Add = 1,
    Sub = 2,
    And = 3,
    Or = 5,
    Xor = 6,
    Max = 7,
    Min = 8,
    UMax = 9,
    UMin = 10,
}

#[derive(Debug, Clone)]
pub(crate) enum Op {
    Bin { op: BinOp, a: V, b: V, fast_math: u64 },
    Cast { op: CastOp, v: V },
    Cmp { pred: u8, a: V, b: V },
    Select { cond: V, t: V, f: V },
    ExtractElement { vec: V, idx: V },
    InsertElement { vec: V, elt: V, idx: V },
    ExtractValue { agg: V, idx: u32 },
    InsertValue { agg: V, elt: V, idx: u32 },
    Gep { inbounds: bool, pointee: Ty, ptr: V, indices: Vec<V> },
    Load { ptr: V, align_log2: u8, volatile: bool },
    Store { ptr: V, val: V, align_log2: u8, volatile: bool },
    Alloca { value_ty: Ty, size_ty: Ty, size: V, align_log2: u8 },
    AtomicRmw { op: RmwOp, ptr: V, val: V, ordering: u8, scope: u8 },
    CmpXchg { ptr: V, cmp: V, new: V, succ_order: u8, fail_order: u8, scope: u8 },
    Call { func: u32, args: Vec<V> },
    Phi(Vec<(V, usize)>),
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Term {
    Ret,
    RetVal(V),
    Br(usize),
    CondBr(V, usize, usize),
}

#[derive(Debug, Clone)]
pub(crate) struct Inst {
    pub ty: Ty,
    pub op: Op,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Block {
    pub phis: Vec<u32>,
    pub body: Vec<u32>,
    pub term: Option<Term>,
}

#[derive(Debug, Clone)]
pub(crate) struct Global {
    pub name: String,
    pub value_ty: Ty,
    pub space: u32,
    pub init_const: Option<u32>,
    pub internal: bool,
    pub is_const: bool,
    pub align_log2: u8,
}

#[derive(Debug, Clone)]
pub(crate) struct Func {
    pub name: String,
    pub fn_ty: Ty,
    pub is_proto: bool,
    /// `0` = none, `1..` = paramattr list index (1-based).
    pub param_attr: u64,
    pub unnamed_addr: u64,
}

#[derive(Debug, Clone)]
pub(crate) enum Md {
    Str(String),
    Val(Ty, V),
    Node(Vec<Option<u32>>),
}

/// Complete AIR 2.7 compute kernel module ready to serialize to LLVM `VERSION=2` bitcode.
pub(crate) struct AirModule {
    types: Vec<TypeDef>,
    type_map: HashMap<TypeDef, Ty>,
    consts: Vec<(Ty, Const)>,
    const_map: HashMap<(Ty, Const), u32>,
    globals: Vec<Global>,
    funcs: Vec<Func>,
    func_map: HashMap<String, u32>,
    /// Index of the kernel definition in `funcs`.
    pub entry_func: u32,
    /// Kernel argument types (mirroring `funcs[entry_func].fn_ty`).
    arg_tys: Vec<Ty>,
    insts: Vec<Inst>,
    pub blocks: Vec<Block>,
    /// Optional child blocks placed immediately after a parent block when
    /// finalizing bitcode order (keeps original `BlockId`s stable during lowering).
    block_children: Vec<Vec<usize>>,
    mds: Vec<Md>,
    named_mds: Vec<(String, Vec<u32>)>,
    /// Emits `air.compile.fast_math_enable` vs `air.compile.fast_math_disable` in `!air.compile_options`.
    pub fast_math: bool,
}

#[allow(dead_code)]
impl AirModule {
    pub fn new() -> Self {
        Self {
            types: Vec::new(),
            type_map: HashMap::new(),
            consts: Vec::new(),
            const_map: HashMap::new(),
            globals: Vec::new(),
            funcs: Vec::new(),
            func_map: HashMap::new(),
            entry_func: 0,
            arg_tys: Vec::new(),
            insts: Vec::new(),
            blocks: Vec::new(),
            block_children: Vec::new(),
            mds: Vec::new(),
            named_mds: Vec::new(),
            fast_math: false,
        }
    }

    pub fn ty(&mut self, def: TypeDef) -> Ty {
        if let Some(&id) = self.type_map.get(&def) {
            return id;
        }
        let id = Ty(self.types.len() as u32);
        self.types.push(def.clone());
        self.type_map.insert(def, id);
        id
    }

    pub fn void(&mut self) -> Ty { self.ty(TypeDef::Void) }
    pub fn i1(&mut self) -> Ty { self.ty(TypeDef::Int(1)) }
    pub fn i8(&mut self) -> Ty { self.ty(TypeDef::Int(8)) }
    pub fn i16(&mut self) -> Ty { self.ty(TypeDef::Int(16)) }
    pub fn i32(&mut self) -> Ty { self.ty(TypeDef::Int(32)) }
    pub fn i64(&mut self) -> Ty { self.ty(TypeDef::Int(64)) }
    pub fn half(&mut self) -> Ty { self.ty(TypeDef::Half) }
    pub fn f32(&mut self) -> Ty { self.ty(TypeDef::Float) }
    pub fn vec(&mut self, n: u32, elem: Ty) -> Ty { self.ty(TypeDef::Vector(n, elem)) }
    pub fn array(&mut self, n: u32, elem: Ty) -> Ty { self.ty(TypeDef::Array(n, elem)) }
    pub fn ptr(&mut self, pointee: Ty, space: u32) -> Ty { self.ty(TypeDef::Ptr(pointee, space)) }
    pub fn opaque(&mut self, name: &str) -> Ty { self.ty(TypeDef::OpaqueStruct(name.to_owned())) }
    pub fn anon_struct(&mut self, fields: Vec<Ty>) -> Ty { self.ty(TypeDef::AnonStruct(fields)) }
    pub fn fn_ty(&mut self, ret: Ty, params: Vec<Ty>) -> Ty { self.ty(TypeDef::Func(ret, params)) }
    pub fn metadata_ty(&mut self) -> Ty { self.ty(TypeDef::Metadata) }
    pub fn label_ty(&mut self) -> Ty { self.ty(TypeDef::Label) }

    pub fn type_def(&self, ty: Ty) -> &TypeDef {
        &self.types[ty.0 as usize]
    }

    pub fn const_val(&mut self, ty: Ty, c: Const) -> V {
        let key = (ty, c);
        if let Some(&idx) = self.const_map.get(&key) {
            return V::Const(idx);
        }
        let idx = self.consts.len() as u32;
        self.consts.push(key.clone());
        self.const_map.insert(key, idx);
        V::Const(idx)
    }

    pub fn c_i1(&mut self, v: bool) -> V {
        let t = self.i1();
        self.const_val(t, Const::Int(i64::from(v)))
    }
    pub fn c_i16(&mut self, v: i16) -> V {
        let t = self.i16();
        self.const_val(t, Const::Int(i64::from(v)))
    }
    pub fn c_i32(&mut self, v: i32) -> V {
        let t = self.i32();
        self.const_val(t, Const::Int(i64::from(v)))
    }
    pub fn c_u32(&mut self, v: u32) -> V {
        let t = self.i32();
        self.const_val(t, Const::Int(i64::from(v as i32)))
    }
    pub fn c_i64(&mut self, v: i64) -> V {
        let t = self.i64();
        self.const_val(t, Const::Int(v))
    }
    pub fn c_v2i32(&mut self, x: i32, y: i32) -> V {
        let i32_ty = self.i32();
        let vty = self.vec(2, i32_ty);
        if x == 0 && y == 0 {
            return self.c_zero(vty);
        }
        let V::Const(ix) = self.c_i32(x) else { unreachable!() };
        let V::Const(iy) = self.c_i32(y) else { unreachable!() };
        self.c_agg(vty, &[ix, iy])
    }
    pub fn c_v3i32(&mut self, x: i32, y: i32, z: i32) -> V {
        let i32_ty = self.i32();
        let vty = self.vec(3, i32_ty);
        if x == 0 && y == 0 && z == 0 {
            return self.c_zero(vty);
        }
        let V::Const(ix) = self.c_i32(x) else { unreachable!() };
        let V::Const(iy) = self.c_i32(y) else { unreachable!() };
        let V::Const(iz) = self.c_i32(z) else { unreachable!() };
        self.c_agg(vty, &[ix, iy, iz])
    }
    pub fn c_f32(&mut self, bits: u32) -> V {
        let t = self.f32();
        self.const_val(t, Const::Float(bits))
    }
    pub fn c_f16(&mut self, bits: u16) -> V {
        let t = self.half();
        self.const_val(t, Const::Half(bits))
    }
    pub fn c_undef(&mut self, ty: Ty) -> V {
        self.const_val(ty, Const::Undef)
    }
    pub fn c_zero(&mut self, ty: Ty) -> V {
        self.const_val(ty, Const::Zero)
    }
    pub fn c_agg(&mut self, ty: Ty, elts: &[u32]) -> V {
        self.const_val(ty, Const::Aggregate(elts.to_vec()))
    }

    /// Returns the integer value if `v` is a scalar integer constant.
    pub(crate) fn const_of(&self, v: V) -> Option<&Const> {
        let V::Const(index) = v else { return None };
        self.consts.get(index as usize).map(|(_, value)| value)
    }

    pub fn const_int(&self, v: V) -> Option<i64> {
        let V::Const(ci) = v else { return None };
        match self.consts.get(ci as usize)?.1 {
            Const::Int(n) => Some(n),
            _ => None,
        }
    }

    pub(crate) fn const_f32(&self, v: V) -> Option<u32> {
        let V::Const(ci) = v else { return None };
        match self.consts.get(ci as usize)?.1 {
            Const::Float(bits) => Some(bits),
            _ => None,
        }
    }

    #[allow(dead_code)]
    pub(crate) fn const_f16(&self, v: V) -> Option<u16> {
        let V::Const(ci) = v else { return None };
        match self.consts.get(ci as usize)?.1 {
            Const::Half(bits) => Some(bits),
            _ => None,
        }
    }

    pub(crate) fn value_ty(&self, v: V) -> Option<Ty> {
        match v {
            V::Arg(i) => self.arg_tys.get(i as usize).copied(),
            V::Const(i) => self.consts.get(i as usize).map(|(t, _)| *t),
            V::Inst(i) => self.insts.get(i as usize).map(|inst| inst.ty),
            V::Global(_) | V::Func(_) => None,
        }
    }

    pub(crate) fn ptr_space(&self, v: V) -> Option<u32> {
        match v {
            V::Global(i) => self.globals.get(i as usize).map(|g| g.space),
            _ => self.value_ty(v).and_then(|t| match self.types.get(t.0 as usize) {
                Some(TypeDef::Ptr(_, sp)) => Some(*sp),
                _ => None,
            }),
        }
    }

    pub(crate) fn is_addrspace2_ptr(&self, v: V) -> bool {
        self.ptr_space(v) == Some(2)
    }

    pub(crate) fn inst(&self, id: u32) -> &Inst {
        &self.insts[id as usize]
    }

    pub(crate) fn inst_mut(&mut self, id: u32) -> &mut Inst {
        &mut self.insts[id as usize]
    }

    pub(crate) fn insts_len(&self) -> usize {
        self.insts.len()
    }

    pub(crate) fn funcs(&self) -> &[Func] {
        &self.funcs
    }

    pub(crate) fn new_inst(&mut self, ty: Ty, op: Op) -> u32 {
        let id = self.insts.len() as u32;
        self.insts.push(Inst { ty, op });
        id
    }

    /// Proves conservatively that an `i32` value is unsigned `<= max`.
    pub(crate) fn is_u32_bounded_by(&self, v: V, max: u32) -> bool {
        self.is_u32_bounded_by_depth(v, max, 4)
    }

    fn is_u32_bounded_by_depth(&self, v: V, max: u32, depth: u32) -> bool {
        if let Some(n) = self.const_int(v) {
            return (n as u32) <= max;
        }
        if depth == 0 {
            return false;
        }
        let V::Inst(id) = v else { return false };
        let Some(inst) = self.insts.get(id as usize) else { return false };
        match &inst.op {
            Op::Cast { op: CastOp::ZExt, v: src } => self
                .value_ty(*src)
                .and_then(|t| match self.types.get(t.0 as usize) {
                    Some(TypeDef::Int(bits)) if *bits > 0 && *bits < 32 => {
                        Some(((1u32 << *bits) - 1) <= max)
                    }
                    _ => None,
                })
                .unwrap_or(false),
            Op::Bin { op: BinOp::And, a, b, .. } => {
                self.const_int(*a).is_some_and(|n| (n as u32) <= max)
                    || self.const_int(*b).is_some_and(|n| (n as u32) <= max)
            }
            Op::Bin { op: BinOp::LShr, b, .. } => self
                .const_int(*b)
                .is_some_and(|s| (1..32).contains(&s) && (u32::MAX >> (s as u32)) <= max),
            Op::Call { func, args } => {
                self.funcs
                    .get(*func as usize)
                    .is_some_and(|f| f.name == "llvm.umin.i32")
                    && args.len() == 2
                    && (self.is_u32_bounded_by_depth(args[0], max, depth - 1)
                        || self.is_u32_bounded_by_depth(args[1], max, depth - 1))
            }
            Op::Select { cond, t, f } => {
                if self.is_u32_bounded_by_depth(*t, max, depth - 1)
                    && self.is_u32_bounded_by_depth(*f, max, depth - 1)
                {
                    return true;
                }
                let V::Inst(cid) = *cond else { return false };
                let Some(cinst) = self.insts.get(cid as usize) else { return false };
                let Op::Cmp { pred, a, b } = cinst.op else { return false };
                match pred {
                    // ICMP_UGT (34) / ICMP_UGE (35): select(x > MAX, MAX, x)
                    34 | 35 => {
                        a == *f
                            && self.const_int(b).is_some_and(|n| (n as u32) <= max)
                            && self.is_u32_bounded_by_depth(*t, max, depth - 1)
                    }
                    // ICMP_ULT (36): select(x < MAX+1, x, MAX) or select(MAX < x, MAX, x)
                    36 => {
                        (a == *t
                            && self
                                .const_int(b)
                                .is_some_and(|n| (n as u32) <= max.saturating_add(1))
                            && self.is_u32_bounded_by_depth(*f, max, depth - 1))
                            || (b == *f
                                && self.const_int(a).is_some_and(|n| (n as u32) <= max)
                                && self.is_u32_bounded_by_depth(*t, max, depth - 1))
                    }
                    // ICMP_ULE (37): select(x <= MAX, x, MAX) or select(MAX <= x, MAX, x)
                    37 => {
                        (a == *t
                            && self.const_int(b).is_some_and(|n| (n as u32) <= max)
                            && self.is_u32_bounded_by_depth(*f, max, depth - 1))
                            || (b == *f
                                && self.const_int(a).is_some_and(|n| (n as u32) <= max)
                                && self.is_u32_bounded_by_depth(*t, max, depth - 1))
                    }
                    _ => false,
                }
            }
            _ => false,
        }
    }

    pub fn add_global(
        &mut self,
        name: &str,
        value_ty: Ty,
        space: u32,
        init_const: Option<u32>,
        internal: bool,
        align_log2: u8,
    ) -> V {
        let idx = self.globals.len() as u32;
        self.globals.push(Global {
            name: name.to_owned(),
            value_ty,
            space,
            init_const,
            internal,
            is_const: false,
            align_log2,
        });
        V::Global(idx)
    }

    pub fn add_const_global(
        &mut self,
        name: &str,
        value_ty: Ty,
        space: u32,
        init_const: u32,
        internal: bool,
        align_log2: u8,
    ) -> V {
        let idx = self.globals.len() as u32;
        self.globals.push(Global {
            name: name.to_owned(),
            value_ty,
            space,
            init_const: Some(init_const),
            internal,
            is_const: true,
            align_log2,
        });
        V::Global(idx)
    }

    pub fn define_entry(&mut self, name: &str, params: Vec<Ty>) -> u32 {
        let void = self.void();
        self.define_entry_with_ret(name, void, params)
    }

    pub fn define_entry_with_ret(&mut self, name: &str, ret_ty: Ty, params: Vec<Ty>) -> u32 {
        let fn_ty = self.fn_ty(ret_ty, params.clone());
        let idx = self.funcs.len() as u32;
        self.funcs.push(Func {
            name: name.to_owned(),
            fn_ty,
            is_proto: false,
            param_attr: 0,
            unnamed_addr: 2, // local_unnamed_addr
        });
        self.func_map.insert(name.to_owned(), idx);
        self.entry_func = idx;
        self.arg_tys = params;
        idx
    }

    pub fn declare_fn(&mut self, name: &str, ret: Ty, params: Vec<Ty>, param_attr: u64) -> u32 {
        if let Some(&idx) = self.func_map.get(name) {
            return idx;
        }
        let fn_ty = self.fn_ty(ret, params);
        let idx = self.funcs.len() as u32;
        self.funcs.push(Func {
            name: name.to_owned(),
            fn_ty,
            is_proto: true,
            param_attr,
            unnamed_addr: 2,
        });
        self.func_map.insert(name.to_owned(), idx);
        idx
    }

    pub fn entry_fn_ty(&self) -> Ty {
        self.funcs[self.entry_func as usize].fn_ty
    }

    pub fn add_block(&mut self) -> usize {
        let id = self.blocks.len();
        self.blocks.push(Block::default());
        self.block_children.push(Vec::new());
        id
    }

    /// Allocates a new block logically ordered immediately after `parent`
    /// once `finalize_block_order()` runs.
    pub fn add_block_after(&mut self, parent: usize) -> usize {
        let id = self.add_block();
        self.block_children[parent].push(id);
        id
    }

    /// Reorders `self.blocks` so any blocks created via `add_block_after` sit
    /// immediately after their parent, rewriting all `Br`, `CondBr`, and `Phi`
    /// block indices. Guarantees strict dominance order for `write()`.
    pub fn finalize_block_order(&mut self) {
        if self.block_children.iter().all(Vec::is_empty) {
            return;
        }
        let n = self.blocks.len();
        let mut is_child = vec![false; n];
        for children in &self.block_children {
            for &c in children {
                is_child[c] = true;
            }
        }
        let mut order = Vec::with_capacity(n);
        fn visit(b: usize, children: &[Vec<usize>], out: &mut Vec<usize>) {
            out.push(b);
            for &c in &children[b] {
                visit(c, children, out);
            }
        }
        for b in 0..n {
            if !is_child[b] {
                visit(b, &self.block_children, &mut order);
            }
        }
        debug_assert_eq!(order.len(), n);
        let mut old_to_new = vec![0usize; n];
        for (new_i, &old_i) in order.iter().enumerate() {
            old_to_new[old_i] = new_i;
        }
        let mut new_blocks = Vec::with_capacity(n);
        let old_blocks = std::mem::take(&mut self.blocks);
        let mut slots: Vec<Option<Block>> = old_blocks.into_iter().map(Some).collect();
        for old_i in order {
            let mut blk = slots[old_i].take().unwrap();
            blk.term = blk.term.map(|t| match t {
                Term::Ret => Term::Ret,
                Term::RetVal(v) => Term::RetVal(v),
                Term::Br(dst) => Term::Br(old_to_new[dst]),
                Term::CondBr(c, t, f) => Term::CondBr(c, old_to_new[t], old_to_new[f]),
            });
            new_blocks.push(blk);
        }
        for inst in &mut self.insts {
            if let Op::Phi(ref mut incoming) = inst.op {
                for (_, pred_bb) in incoming.iter_mut() {
                    *pred_bb = old_to_new[*pred_bb];
                }
            }
        }
        self.blocks = new_blocks;
        self.block_children = vec![Vec::new(); n];
    }

    /// Puts the blocks in the order given (every block once), rewriting all `Br`, `CondBr` and
    /// `Phi` block indices.
    pub(crate) fn reorder_blocks(&mut self, order: &[usize]) {
        let n = self.blocks.len();
        debug_assert_eq!(order.len(), n);
        let mut old_to_new = vec![0usize; n];
        for (new_i, &old_i) in order.iter().enumerate() {
            old_to_new[old_i] = new_i;
        }
        let old_blocks = std::mem::take(&mut self.blocks);
        let mut slots: Vec<Option<Block>> = old_blocks.into_iter().map(Some).collect();
        let mut new_blocks = Vec::with_capacity(n);
        for &old_i in order {
            let mut blk = slots[old_i].take().unwrap();
            blk.term = blk.term.map(|t| match t {
                Term::Br(dst) => Term::Br(old_to_new[dst]),
                Term::CondBr(c, t, f) => Term::CondBr(c, old_to_new[t], old_to_new[f]),
                other => other,
            });
            new_blocks.push(blk);
        }
        for inst in &mut self.insts {
            if let Op::Phi(ref mut incoming) = inst.op {
                for (_, pred_bb) in incoming.iter_mut() {
                    *pred_bb = old_to_new[*pred_bb];
                }
            }
        }
        self.blocks = new_blocks;
        self.block_children = vec![Vec::new(); n];
    }

    /// Leaves out the blocks not kept, rewriting all `Br`, `CondBr` and `Phi` block indices. No
    /// kept block may lead to one left out, nor a phi of a kept block come from one.
    pub(crate) fn keep_blocks(&mut self, kept: &[bool]) {
        debug_assert_eq!(kept.len(), self.blocks.len());
        let mut new_index = vec![usize::MAX; kept.len()];
        let mut count = 0;
        for (old, _) in kept.iter().enumerate().filter(|(_, kept)| **kept) {
            new_index[old] = count;
            count += 1;
        }
        let old_blocks = std::mem::take(&mut self.blocks);
        for (mut block, _) in old_blocks.into_iter().zip(kept).filter(|(_, kept)| **kept) {
            block.term = block.term.map(|term| match term {
                Term::Br(to) => Term::Br(new_index[to]),
                Term::CondBr(test, yes, no) => Term::CondBr(test, new_index[yes], new_index[no]),
                other => other,
            });
            self.blocks.push(block);
        }
        let phis: Vec<u32> = self.blocks.iter().flat_map(|block| block.phis.iter().copied()).collect();
        for phi in phis {
            if let Op::Phi(comes) = &mut self.insts[phi as usize].op {
                for (_, way) in comes.iter_mut() {
                    *way = new_index[*way];
                }
            }
        }
        self.block_children = vec![Vec::new(); self.blocks.len()];
    }

    pub fn emit(&mut self, block: usize, ty: Ty, op: Op) -> V {
        let id = self.insts.len() as u32;
        let is_phi = matches!(op, Op::Phi(_));
        self.insts.push(Inst { ty, op });
        if is_phi {
            self.blocks[block].phis.push(id);
        } else {
            self.blocks[block].body.push(id);
        }
        V::Inst(id)
    }

    /// Inserts a stack `alloca` at the front of `entry_block` so loop/branch
    /// allocations never grow the thread stack dynamically.
    pub fn emit_front(&mut self, block: usize, ty: Ty, op: Op) -> V {
        let id = self.insts.len() as u32;
        self.insts.push(Inst { ty, op });
        self.blocks[block].body.insert(0, id);
        V::Inst(id)
    }

    pub fn set_phi_incoming(&mut self, phi: V, incoming: Vec<(V, usize)>) {
        if let V::Inst(id) = phi
            && let Op::Phi(ref mut list) = self.insts[id as usize].op
        {
            *list = incoming;
        }
    }

    pub fn terminate(&mut self, block: usize, term: Term) {
        self.blocks[block].term = Some(term);
    }

    pub fn md_str(&mut self, s: &str) -> u32 {
        let id = self.mds.len() as u32;
        self.mds.push(Md::Str(s.to_owned()));
        id
    }

    pub fn md_val(&mut self, ty: Ty, v: V) -> u32 {
        let id = self.mds.len() as u32;
        self.mds.push(Md::Val(ty, v));
        id
    }

    pub fn md_node(&mut self, ops: Vec<Option<u32>>) -> u32 {
        let id = self.mds.len() as u32;
        self.mds.push(Md::Node(ops));
        id
    }

    pub fn named_md(&mut self, name: &str, nodes: Vec<u32>) {
        self.named_mds.push((name.to_owned(), nodes));
    }

    /// Emits standard AIR 2.7 module flags, version, language version, ident, and stage metadata.
    pub fn finish_stage_metadata(&mut self, named_key: &str, entry_md_ops: Vec<Option<u32>>) {
        let i32_ty = self.i32();
        let _ = self.metadata_ty();
        let _ = self.label_ty();

        let c0 = self.c_i32(0);
        let c1 = self.c_i32(1);
        let c2 = self.c_i32(2);
        let c3 = self.c_i32(3);
        let c4 = self.c_i32(4);
        let c7 = self.c_i32(7);
        let c8 = self.c_i32(8);
        let c16 = self.c_i32(16);
        let c31 = self.c_i32(31);
        let c128 = self.c_i32(128);

        let mut flags = Vec::with_capacity(8);
        for (beh, name, val) in [
            (c1, "wchar_size", c4),
            (c7, "air.max_device_buffers", c31),
            (c7, "air.max_constant_buffers", c31),
            (c7, "air.max_threadgroup_buffers", c31),
            (c7, "air.max_textures", c128),
            (c7, "air.max_read_write_textures", c8),
            (c7, "air.max_samplers", c16),
            (c7, "agx.allow_mismatched_component_counts", c1),
        ] {
            let mb = self.md_val(i32_ty, beh);
            let ms = self.md_str(name);
            let mv = self.md_val(i32_ty, val);
            flags.push(self.md_node(vec![Some(mb), Some(ms), Some(mv)]));
        }
        self.named_md("llvm.module.flags", flags);

        let ident_s = self.md_str("hayt");
        let ident_n = self.md_node(vec![Some(ident_s)]);
        self.named_md("llvm.ident", vec![ident_n]);

        let mv2 = self.md_val(i32_ty, c2);
        let mv7 = self.md_val(i32_ty, c7);
        let mv0 = self.md_val(i32_ty, c0);
        let air_ver = self.md_node(vec![Some(mv2), Some(mv7), Some(mv0)]);
        self.named_md("air.version", vec![air_ver]);

        let metal_s = self.md_str("Metal");
        let mv3 = self.md_val(i32_ty, c3);
        let lang_ver = self.md_node(vec![Some(metal_s), Some(mv3), Some(mv2), Some(mv0)]);
        self.named_md("air.language_version", vec![lang_ver]);

        let stage_md = self.md_node(entry_md_ops);
        self.named_md(named_key, vec![stage_md]);

        // Match Apple `!air.compile_options` while preserving subnormals (shader bit-patterns
        // packed into float texture buffers rely on denorms) and keeping strict IEEE fast_math_disable
        // so AGX preserves isnan/isinf guards in denoisers & exposure.
        let fm_s = self.md_str("air.compile.fast_math_disable");
        let fm_n = self.md_node(vec![Some(fm_s)]);
        let fbf_s = self.md_str("air.compile.framebuffer_fetch_enable");
        let fbf_n = self.md_node(vec![Some(fbf_s)]);
        self.named_md("air.compile_options", vec![fm_n, fbf_n]);
    }

    /// Emits standard AIR 2.7 module flags, version, language version, ident, and kernel metadata.
    pub fn finish_kernel_metadata(&mut self, max_work_group_size: u32, args_md: Vec<u32>) {
        let i32_ty = self.i32();
        let entry_fn_ty = self.funcs[self.entry_func as usize].fn_ty;
        let entry_ptr_ty = self.ptr(entry_fn_ty, 0);
        let cwg = self.c_u32(max_work_group_size.max(1));
        let empty = self.md_node(vec![]);
        let entry_md = self.md_val(entry_ptr_ty, V::Func(self.entry_func));
        let args_node = self.md_node(args_md.into_iter().map(Some).collect());
        let wg_s = self.md_str("air.max_work_group_size");
        let wg_v = self.md_val(i32_ty, cwg);
        let wg_node = self.md_node(vec![Some(wg_s), Some(wg_v)]);
        self.finish_stage_metadata("air.kernel", vec![Some(entry_md), Some(empty), Some(args_node), Some(wg_node)]);
    }

    pub fn write(&self) -> Vec<u8> {
        let void_ty = self.type_map.get(&TypeDef::Void).copied();

        // Build STRTAB once for all globals and functions.
        let mut strtab = Vec::<u8>::new();
        let mut add_str = |s: &str| -> (u64, u64) {
            let off = strtab.len() as u64;
            strtab.extend_from_slice(s.as_bytes());
            (off, s.len() as u64)
        };
        let g_spans: Vec<(u64, u64)> = self.globals.iter().map(|g| add_str(&g.name)).collect();
        let f_spans: Vec<(u64, u64)> = self.funcs.iter().map(|f| add_str(&f.name)).collect();

        // Global value IDs: globals, funcs, module constants, entry args, instructions.
        let g_count = self.globals.len() as u32;
        let f_base = g_count;
        let f_count = self.funcs.len() as u32;
        let c_base = f_base + f_count;
        let c_count = self.consts.len() as u32;
        let arg_base = c_base + c_count;
        let arg_count = self.arg_tys.len() as u32;
        let inst_base = arg_base + arg_count;

        let mut inst_abs = vec![u32::MAX; self.insts.len()];
        let mut next_id = inst_base;
        for b in &self.blocks {
            for &id in b.phis.iter().chain(&b.body) {
                if Some(self.insts[id as usize].ty) != void_ty {
                    inst_abs[id as usize] = next_id;
                    next_id += 1;
                }
            }
        }
        let abs = |v: V| -> u32 {
            match v {
                V::Global(i) => i,
                V::Func(i) => f_base + i,
                V::Const(i) => c_base + i,
                V::Arg(i) => arg_base + i,
                V::Inst(i) => {
                    let id = inst_abs[i as usize];
                    assert_ne!(id, u32::MAX, "use of void instruction in AIR");
                    id
                }
            }
        };

        let mut w = Writer::with_capacity(self.insts.len() * 16 + 2048);
        w.bytes(b"BC\xC0\xDE");

        // IDENTIFICATION_BLOCK (13)
        w.enter(13, 4);
        w.record(1, &chars("hayt"));
        w.record(2, &[0]);
        w.exit();

        // MODULE_BLOCK (8)
        w.enter(8, 3);
        w.record(1, &[2]); // VERSION = 2

        // PARAMATTR_GROUP_BLOCK (10) & PARAMATTR_BLOCK (9)
        // LLVM VERSION=2 enum IDs (verified via llvm-as + llvm-bcanalyzer):
        //   18 = nounwind, 20 = readnone, 21 = readonly, 43 = convergent, 45 = argmemonly.
        // Group 1 = { nounwind }
        // Group 2 = { convergent nounwind }
        // Group 3 = { nounwind readnone }
        // Group 4 = { argmemonly nounwind readonly }
        // Group 5 = { argmemonly convergent nounwind readonly }
        // Group 6 = { argmemonly nounwind }
        w.enter(10, 3);
        for (id, attrs) in [
            (1u64, &[18u64][..]),
            (2u64, &[43u64, 18u64][..]),
            (3u64, &[18u64, 20u64][..]),
            (4u64, &[45u64, 18u64, 21u64][..]),
            (5u64, &[45u64, 43u64, 18u64, 21u64][..]),
            (6u64, &[45u64, 18u64][..]),
        ] {
            let mut rec = vec![id, 0xFFFF_FFFF];
            for &a in attrs {
                rec.push(0);
                rec.push(a);
            }
            w.record(3, &rec);
        }
        w.exit();
        w.enter(9, 3);
        w.record(2, &[1]);
        w.record(2, &[2]);
        w.record(2, &[3]);
        w.record(2, &[4]);
        w.record(2, &[5]);
        w.record(2, &[6]);
        w.exit();

        // TYPE_BLOCK (17)
        w.enter(17, 4);
        w.record(1, &[self.types.len() as u64]);
        for t in &self.types {
            match t {
                TypeDef::Void => w.record(2, &[]),
                TypeDef::Float => w.record(3, &[]),
                TypeDef::Label => w.record(5, &[]),
                TypeDef::Int(b) => w.record(7, &[u64::from(*b)]),
                TypeDef::Ptr(p, space) => w.record(8, &[u64::from(p.0), u64::from(*space)]),
                TypeDef::Half => w.record(10, &[]),
                TypeDef::Array(n, e) => w.record(11, &[u64::from(*n), u64::from(e.0)]),
                TypeDef::Vector(n, e) => w.record(12, &[u64::from(*n), u64::from(e.0)]),
                TypeDef::Metadata => w.record(16, &[]),
                TypeDef::OpaqueStruct(name) => {
                    w.record(19, &chars(name));
                    w.record(6, &[0]); // TYPE_CODE_OPAQUE = 6
                }
                TypeDef::AnonStruct(fields) => {
                    let mut r = vec![0u64];
                    r.extend(fields.iter().map(|f| u64::from(f.0)));
                    w.record(18, &r);
                }
                TypeDef::Func(ret, params) => {
                    let mut r = vec![0u64, u64::from(ret.0)];
                    r.extend(params.iter().map(|p| u64::from(p.0)));
                    w.record(21, &r);
                }
            }
        }
        w.exit();

        w.record(2, &chars(AIR_TRIPLE));
        w.record(3, &chars(AIR_DATALAYOUT));
        w.record(16, &chars("main")); // SOURCE_FILENAME = 16

        // GLOBALVAR (7) in VERSION=2: [strtab_off, strtab_len, val_ty, (space<<2)|2|const, init+1, linkage, align_log2+1, ...]
        for (g, &(off, len)) in self.globals.iter().zip(&g_spans) {
            let init = g.init_const.map_or(0, |i| u64::from(c_base + i) + 1);
            let linkage = if g.internal { 3u64 } else { 0u64 };
            let flags = (u64::from(g.space) << 2) | 2 | u64::from(g.is_const);
            w.record(
                7,
                &[
                    off,
                    len,
                    u64::from(g.value_ty.0),
                    flags,
                    init,
                    linkage,
                    u64::from(g.align_log2) + 1,
                    0, 0, 0, 0, 0, 0, 0, 0, 1, 3, 0,
                ],
            );
        }

        // FUNCTION (8) in VERSION=2: 21 operands [strtab_off, strtab_len, fn_ty, cc, isproto, linkage, paramattr, align, sec, vis, gc, unnamed_addr, ...]
        for (f, &(off, len)) in self.funcs.iter().zip(&f_spans) {
            let attr = f.param_attr.min(6);
            w.record(
                8,
                &[
                    off,
                    len,
                    u64::from(f.fn_ty.0),
                    0,
                    u64::from(f.is_proto),
                    0,
                    attr,
                    0, 0, 0, 0,
                    f.unnamed_addr,
                    0, 0, 0, 0, 0, 0, 0, 0, 0,
                ],
            );
        }

        // CONSTANTS_BLOCK (11)
        w.enter(11, 4);
        let mut cur_ty: Option<Ty> = None;
        for (ty, c) in &self.consts {
            if cur_ty != Some(*ty) {
                w.record(1, &[u64::from(ty.0)]);
                cur_ty = Some(*ty);
            }
            match c {
                Const::Zero => w.record(2, &[]),
                Const::Undef => w.record(3, &[]),
                Const::Int(v) => w.record(4, &[signed(*v)]),
                Const::Float(bits) => w.record(6, &[u64::from(*bits)]),
                Const::Half(bits) => w.record(6, &[u64::from(*bits)]),
                Const::Aggregate(elts) => {
                    let r: Vec<u64> = elts.iter().map(|&i| u64::from(c_base + i)).collect();
                    w.record(7, &r);
                }
            }
        }
        w.exit();

        let has_inv_loads = self.blocks.iter().any(|b| {
            b.body.iter().any(|&id| {
                matches!(
                    self.insts[id as usize].op,
                    Op::Load { ptr, volatile: false, .. } if self.is_addrspace2_ptr(ptr)
                )
            })
        });

        // METADATA_BLOCK (15)
        w.enter(15, 4);
        let mut inv_empty_md: Option<u64> = None;
        for (mi, md) in self.mds.iter().enumerate() {
            match md {
                Md::Str(s) => w.record(1, &chars(s)),
                Md::Val(ty, v) => w.record(2, &[u64::from(ty.0), u64::from(abs(*v))]),
                Md::Node(ops) => {
                    if ops.is_empty() && inv_empty_md.is_none() {
                        inv_empty_md = Some(mi as u64);
                    }
                    let r: Vec<u64> = ops.iter().map(|o| o.map_or(0, |m| u64::from(m) + 1)).collect();
                    w.record(3, &r);
                }
            }
        }
        let inv_empty_md = if has_inv_loads {
            Some(inv_empty_md.unwrap_or_else(|| {
                let id = self.mds.len() as u64;
                w.record(3, &[]);
                id
            }))
        } else {
            None
        };
        for (name, nodes) in &self.named_mds {
            w.record(4, &chars(name));
            let r: Vec<u64> = nodes.iter().map(|&m| u64::from(m)).collect();
            w.record(10, &r);
        }
        w.exit();

        if has_inv_loads {
            // METADATA_KIND_BLOCK (22): register kind 6 = "invariant.load"
            w.enter(22, 3);
            let mut kind_rec = vec![6u64];
            kind_rec.extend(chars("invariant.load"));
            w.record(6, &kind_rec);
            w.exit();
        }

        // FUNCTION_BLOCK (12) for entry kernel
        w.enter(12, 4);
        w.record(1, &[self.blocks.len() as u64]);
        let mut cur_id = inst_base;
        let mut inst_seq: u64 = 0;
        let mut inv_loads: Vec<u64> = Vec::new();
        let mut rec = Vec::with_capacity(16);
        for b in &self.blocks {
            for &id in &b.phis {
                let inst = &self.insts[id as usize];
                if let Op::Phi(incoming) = &inst.op {
                    rec.clear();
                    rec.push(u64::from(inst.ty.0));
                    for &(val, pred_bb) in incoming {
                        rec.push(signed(i64::from(cur_id) - i64::from(abs(val))));
                        rec.push(pred_bb as u64);
                    }
                    w.record(16, &rec);
                }
                if Some(inst.ty) != void_ty {
                    cur_id += 1;
                }
                inst_seq += 1;
            }
            for &id in &b.body {
                let inst = &self.insts[id as usize];
                let rel = |v: V| -> u64 {
                    let a = abs(v);
                    assert!(a < cur_id, "forward non-phi ref in AIR ({a} >= {cur_id})");
                    u64::from(cur_id - a)
                };
                match &inst.op {
                    Op::Bin { op, a, b, fast_math } => {
                        if *fast_math != 0 {
                            w.record(2, &[rel(*a), rel(*b), *op as u64, *fast_math]);
                        } else {
                            w.record(2, &[rel(*a), rel(*b), *op as u64]);
                        }
                    }
                    Op::Cast { op, v } => w.record(3, &[rel(*v), u64::from(inst.ty.0), *op as u64]),
                    Op::ExtractElement { vec, idx } => w.record(6, &[rel(*vec), rel(*idx)]),
                    Op::InsertElement { vec, elt, idx } => {
                        w.record(7, &[rel(*vec), rel(*elt), rel(*idx)])
                    }
                    Op::ExtractValue { agg, idx } => w.record(26, &[rel(*agg), u64::from(*idx)]),
                    Op::InsertValue { agg, elt, idx } => {
                        w.record(27, &[rel(*agg), rel(*elt), u64::from(*idx)])
                    }
                    Op::Cmp { pred, a, b } => w.record(28, &[rel(*a), rel(*b), u64::from(*pred)]),
                    Op::Select { cond, t, f } => w.record(29, &[rel(*t), rel(*f), rel(*cond)]),
                    Op::Gep { inbounds, pointee, ptr, indices } => {
                        rec.clear();
                        rec.push(u64::from(*inbounds));
                        rec.push(u64::from(pointee.0));
                        rec.push(rel(*ptr));
                        for &ix in indices {
                            rec.push(rel(ix));
                        }
                        w.record(43, &rec);
                    }
                    Op::Load { ptr, align_log2, volatile } => {
                        if has_inv_loads && !*volatile && self.is_addrspace2_ptr(*ptr) {
                            inv_loads.push(inst_seq);
                        }
                        w.record(
                            20,
                            &[
                                rel(*ptr),
                                u64::from(inst.ty.0),
                                u64::from(*align_log2) + 1,
                                u64::from(*volatile),
                            ],
                        );
                    }
                    Op::Store { ptr, val, align_log2, volatile } => {
                        w.record(
                            44,
                            &[
                                rel(*ptr),
                                rel(*val),
                                u64::from(*align_log2) + 1,
                                u64::from(*volatile),
                            ],
                        );
                    }
                    Op::Alloca { value_ty, size_ty, size, align_log2 } => {
                        let align_enc = (u64::from(*align_log2) + 1) | (1 << 6); // explicit type bit
                        w.record(
                            19,
                            &[
                                u64::from(value_ty.0),
                                u64::from(size_ty.0),
                                u64::from(abs(*size)),
                                align_enc,
                            ],
                        );
                    }
                    Op::AtomicRmw { op, ptr, val, ordering, scope } => {
                        w.record(
                            38,
                            &[
                                rel(*ptr),
                                rel(*val),
                                *op as u64,
                                0,
                                u64::from(*ordering),
                                u64::from(*scope),
                            ],
                        );
                    }
                    Op::CmpXchg { ptr, cmp, new, succ_order, fail_order, scope } => {
                        w.record(
                            46,
                            &[
                                rel(*ptr),
                                rel(*cmp),
                                rel(*new),
                                0,
                                u64::from(*succ_order),
                                u64::from(*scope),
                                u64::from(*fail_order),
                                0,
                            ],
                        );
                    }
                    Op::Call { func, args } => {
                        rec.clear();
                        rec.push(0); // paramattr
                        rec.push(1 << 15); // explicit function type
                        rec.push(u64::from(self.funcs[*func as usize].fn_ty.0));
                        rec.push(rel(V::Func(*func)));
                        for &a in args {
                            rec.push(rel(a));
                        }
                        w.record(34, &rec);
                    }
                    Op::Phi(_) => unreachable!(),
                }
                if Some(inst.ty) != void_ty {
                    cur_id += 1;
                }
                inst_seq += 1;
            }
            match b.term.expect("AIR block missing terminator") {
                Term::Ret => w.record(10, &[]),
                Term::RetVal(v) => {
                    let a = abs(v);
                    assert!(a < cur_id, "forward ret ref in AIR ({a} >= {cur_id})");
                    w.record(10, &[u64::from(cur_id - a)]);
                }
                Term::Br(t) => w.record(11, &[t as u64]),
                Term::CondBr(c, t, f) => {
                    let a = abs(c);
                    assert!(a < cur_id, "forward cond ref in AIR ({a} >= {cur_id})");
                    w.record(11, &[t as u64, f as u64, u64::from(cur_id - a)]);
                }
            }
            inst_seq += 1;
        }
        if let Some(empty_md) = inv_empty_md
            && !inv_loads.is_empty()
        {
            // METADATA_ATTACHMENT_BLOCK (16): METADATA_ATTACHMENT = 11
            w.enter(16, 3);
            for seq in inv_loads {
                w.record(11, &[seq, 6, empty_md]);
            }
            w.exit();
        }
        w.exit(); // FUNCTION_BLOCK
        w.exit(); // MODULE_BLOCK

        // STRTAB_BLOCK (23) sibling of MODULE_BLOCK
        w.enter(23, 3);
        w.blob_record(1, &strtab);
        w.exit();

        w.finish()
    }
}

fn chars(s: &str) -> Vec<u64> {
    s.bytes().map(u64::from).collect()
}

fn signed(v: i64) -> u64 {
    if v >= 0 {
        (v as u64) << 1
    } else {
        ((-v) as u64) << 1 | 1
    }
}

struct Writer {
    bytes: Vec<u8>,
    cur: u64,
    bits: u32,
    stack: Vec<(u32, usize)>,
}

impl Writer {
    fn with_capacity(cap: usize) -> Self {
        Self {
            bytes: Vec::with_capacity(cap),
            cur: 0,
            bits: 0,
            stack: Vec::new(),
        }
    }

    fn emit(&mut self, v: u64, width: u32) {
        let mask = if width == 64 { u64::MAX } else { (1u64 << width) - 1 };
        self.cur |= (v & mask) << self.bits;
        self.bits += width;
        while self.bits >= 8 {
            self.bytes.push(self.cur as u8);
            self.cur >>= 8;
            self.bits -= 8;
        }
    }

    fn vbr(&mut self, mut v: u64, width: u32) {
        let payload = width - 1;
        let mask = (1u64 << payload) - 1;
        loop {
            let chunk = v & mask;
            v >>= payload;
            if v != 0 {
                self.emit(chunk | (1u64 << payload), width);
            } else {
                self.emit(chunk, width);
                return;
            }
        }
    }

    fn align32(&mut self) {
        if self.bits != 0 {
            self.bytes.push(self.cur as u8);
            self.cur = 0;
            self.bits = 0;
        }
        while (self.bytes.len() & 3) != 0 {
            self.bytes.push(0);
        }
    }

    fn bytes(&mut self, b: &[u8]) {
        debug_assert_eq!(self.bits, 0);
        self.bytes.extend_from_slice(b);
    }

    fn enter(&mut self, block_id: u64, code_width: u32) {
        let cur_w = self.stack.last().map_or(2, |s| s.0);
        self.emit(1, cur_w); // ENTER_SUBBLOCK
        self.vbr(block_id, 8);
        self.vbr(u64::from(code_width), 4);
        self.align32();
        let len_pos = self.bytes.len();
        self.bytes.extend_from_slice(&0u32.to_le_bytes());
        self.stack.push((code_width, len_pos));
    }

    fn exit(&mut self) {
        let (cur_w, len_pos) = self.stack.pop().expect("unmatched exit");
        self.emit(0, cur_w); // END_BLOCK
        self.align32();
        let words = ((self.bytes.len() - len_pos - 4) / 4) as u32;
        self.bytes[len_pos..len_pos + 4].copy_from_slice(&words.to_le_bytes());
    }

    fn record(&mut self, code: u64, ops: &[u64]) {
        let cur_w = self.stack.last().expect("record outside block").0;
        self.emit(3, cur_w); // UNABBREV_RECORD
        self.vbr(code, 6);
        self.vbr(ops.len() as u64, 6);
        for &op in ops {
            self.vbr(op, 6);
        }
    }

    fn blob_record(&mut self, code: u64, data: &[u8]) {
        let cur_w = self.stack.last().expect("blob outside block").0;
        // DEFINE_ABBREV: [literal(code: VBR8), blob]
        self.emit(2, cur_w);
        self.vbr(2, 5);
        self.emit(1, 1);
        self.vbr(code, 8);
        self.emit(0, 1);
        self.emit(5, 3);
        // Emit using abbrev id 4
        self.emit(4, cur_w);
        self.vbr(data.len() as u64, 6);
        self.align32();
        self.bytes.extend_from_slice(data);
        while (self.bytes.len() & 3) != 0 {
            self.bytes.push(0);
        }
    }

    fn finish(mut self) -> Vec<u8> {
        self.align32();
        self.bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_kernel_disassembles_cleanly() {
        let mut m = AirModule::new();
        let i32_ty = m.i32();
        let v3i32 = m.vec(3, i32_ty);
        let top_ab_s = m.opaque("struct.top_level_global_ab");
        let top_ab_p = m.ptr(top_ab_s, 2);
        m.define_entry("main", vec![v3i32, v3i32, top_ab_p]);
        let bb = m.add_block();
        m.terminate(bb, Term::Ret);
        let empty = m.md_node(vec![]);
        let c0 = m.c_i32(0);
        let c1 = m.c_i32(1);
        let c2 = m.c_i32(2);
        let a0 = {
            let v0 = m.md_val(i32_ty, c0);
            let s1 = m.md_str("air.thread_position_in_threadgroup");
            let s2 = m.md_str("air.arg_type_name");
            let s3 = m.md_str("uint3");
            let s4 = m.md_str("air.arg_name");
            let s5 = m.md_str("lid");
            m.md_node(vec![Some(v0), Some(s1), Some(s2), Some(s3), Some(s4), Some(s5)])
        };
        let a1 = {
            let v1 = m.md_val(i32_ty, c1);
            let s1 = m.md_str("air.threadgroup_position_in_grid");
            let s2 = m.md_str("air.arg_type_name");
            let s3 = m.md_str("uint3");
            let s4 = m.md_str("air.arg_name");
            let s5 = m.md_str("tg_id");
            m.md_node(vec![Some(v1), Some(s1), Some(s2), Some(s3), Some(s4), Some(s5)])
        };
        let a2 = {
            let v2 = m.md_val(i32_ty, c2);
            let v1 = m.md_val(i32_ty, c1);
            let s1 = m.md_str("air.indirect_buffer");
            let s2 = m.md_str("air.location_index");
            let s3 = m.md_str("air.read");
            let s4 = m.md_str("air.address_space");
            let s5 = m.md_str("air.struct_type_info");
            let s6 = m.md_str("air.arg_type_name");
            let s7 = m.md_str("struct.top_level_global_ab");
            let s8 = m.md_str("air.arg_name");
            let s9 = m.md_str("top_ab");
            m.md_node(vec![
                Some(v2), Some(s1), Some(s2), Some(v2), Some(v1), Some(s3),
                Some(s4), Some(v2), Some(s5), Some(empty), Some(s6), Some(s7), Some(s8), Some(s9),
            ])
        };
        m.finish_kernel_metadata(64, vec![a0, a1, a2]);
        let bc = m.write();
        assert_eq!(&bc[0..4], b"BC\xC0\xDE");

        let dis = "/opt/homebrew/opt/llvm/bin/llvm-dis";
        if std::path::Path::new(dis).exists() {
            let tmp = std::env::temp_dir().join("hayt-air-unit-empty.bc");
            std::fs::write(&tmp, &bc).unwrap();
            let out = std::process::Command::new(dis)
                .arg(&tmp)
                .arg("-o")
                .arg("-")
                .output()
                .unwrap();
            let _ = std::fs::remove_file(&tmp);
            assert!(
                out.status.success(),
                "llvm-dis failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            let txt = String::from_utf8_lossy(&out.stdout);
            assert!(txt.contains("target triple = \"air64_v27-apple-macosx15.0.0\""));
            assert!(txt.contains("!air.kernel"));
            assert!(txt.contains("!air.compile_options"));
            assert!(!txt.contains("!\"air.compile.denorms_disable\""));
            assert!(txt.contains("!\"air.compile.fast_math_disable\""));
            assert!(txt.contains("!\"air.compile.framebuffer_fetch_enable\""));
        }
    }

    #[test]
    fn compile_options_and_xcrun_metal_parity() {
        let build = |fast_math: bool| -> Vec<u8> {
            let mut m = AirModule::new();
            m.fast_math = fast_math;
            let i32_ty = m.i32();
            m.define_entry("main", vec![i32_ty]);
            let bb = m.add_block();
            m.terminate(bb, Term::Ret);
            m.finish_kernel_metadata(32, vec![]);
            m.write()
        };
        let bc_fm = build(true);
        let bc_no = build(false);
        let dis = "/opt/homebrew/opt/llvm/bin/llvm-dis";
        let opt = "/opt/homebrew/opt/llvm/bin/opt";
        if std::path::Path::new(dis).exists() && std::path::Path::new(opt).exists() {
            for (tag, bc, expect_fm) in [
                ("fm_on", &bc_fm, "air.compile.fast_math_disable"),
                ("fm_off", &bc_no, "air.compile.fast_math_disable"),
            ] {
                let tmp = std::env::temp_dir().join(format!("hayt-air-xcrun-{tag}.bc"));
                std::fs::write(&tmp, bc).unwrap();
                let v = std::process::Command::new(opt)
                    .args(["-mtriple=aarch64-apple-macosx", "-passes=verify", "-disable-output"])
                    .arg(&tmp)
                    .output()
                    .unwrap();
                let d = std::process::Command::new(dis).arg(&tmp).arg("-o").arg("-").output().unwrap();
                let _ = std::fs::remove_file(&tmp);
                assert!(v.status.success(), "{tag} verify failed: {}", String::from_utf8_lossy(&v.stderr));
                assert!(d.status.success(), "{tag} llvm-dis failed");
                let txt = String::from_utf8_lossy(&d.stdout);
                assert!(txt.contains("target triple = \"air64_v27-apple-macosx15.0.0\""));
                assert!(txt.contains(expect_fm), "missing {expect_fm}:\n{txt}");
                assert!(!txt.contains("air.compile.denorms_disable"));
                assert!(txt.contains("air.compile.framebuffer_fetch_enable"));
                assert!(txt.contains("!{i32 2, i32 7, i32 0}"), "missing !air.version {{2, 7, 0}}");
                assert!(txt.contains("!{!\"Metal\", i32 3, i32 2, i32 0}"), "missing !air.language_version");
            }

            // Cross-check against live `xcrun metal -S -emit-llvm` when MetalToolchain is installed.
            let msl_src = "#include <metal_stdlib>\nusing namespace metal;\nkernel void k(device uint *o [[buffer(0)]], uint i [[thread_position_in_grid]]) { o[i] = i; }\n";
            let msl_path = std::env::temp_dir().join("hayt-air-gold.metal");
            let ll_path = std::env::temp_dir().join("hayt-air-gold.ll");
            std::fs::write(&msl_path, msl_src).unwrap();
            let mut cmd = std::process::Command::new("xcrun");
            cmd.args(["-sdk", "macosx", "metal", "-std=metal3.2", "-mmacosx-version-min=15.0", "-S", "-emit-llvm"])
                .arg(&msl_path)
                .arg("-o")
                .arg(&ll_path);
            if std::path::Path::new("/Applications/Xcode.app/Contents/Developer").exists() {
                cmd.env("DEVELOPER_DIR", "/Applications/Xcode.app/Contents/Developer");
            }
            let ok = cmd.output().is_ok_and(|o| o.status.success());
            if ok {
                let gold = std::fs::read_to_string(&ll_path).unwrap();
                assert!(gold.contains("target triple = \"air64_v27-apple-macosx15.0.0\""));
                assert!(gold.contains("!\"air.compile.denorms_disable\""));
                assert!(gold.contains("!\"air.compile.fast_math_enable\""));
                assert!(gold.contains("!\"air.compile.framebuffer_fetch_enable\""));
                assert!(gold.contains("!{i32 2, i32 7, i32 0}"));
                assert!(gold.contains("!{!\"Metal\", i32 3, i32 2, i32 0}"));
                for flag in [
                    "wchar_size",
                    "air.max_device_buffers",
                    "air.max_constant_buffers",
                    "air.max_threadgroup_buffers",
                    "air.max_textures",
                    "air.max_read_write_textures",
                    "air.max_samplers",
                ] {
                    assert!(gold.contains(flag), "gold missing expected flag {flag}");
                }
            }
            let _ = std::fs::remove_file(&msl_path);
            let _ = std::fs::remove_file(&ll_path);
        }
    }

    #[test]
    fn alloca_store_load_disassembles_cleanly() {
        let mut m = AirModule::new();
        let void_ty = m.void();
        let i32_ty = m.i32();
        let i32_p0 = m.ptr(i32_ty, 0);
        m.define_entry("main", vec![i32_ty]);
        let bb = m.add_block();
        let c1 = m.c_i32(1);
        let slot = m.emit(bb, i32_p0, Op::Alloca { value_ty: i32_ty, size_ty: i32_ty, size: c1, align_log2: 2 });
        m.emit(bb, void_ty, Op::Store { ptr: slot, val: V::Arg(0), align_log2: 2, volatile: false });
        let _ = m.emit(bb, i32_ty, Op::Load { ptr: slot, align_log2: 2, volatile: false });
        m.terminate(bb, Term::Ret);
        m.finish_kernel_metadata(64, vec![]);
        let bc = m.write();
        let dis = "/opt/homebrew/opt/llvm/bin/llvm-dis";
        if !std::path::Path::new(dis).exists() {
            return;
        }
        let tmp = std::env::temp_dir().join("hayt-air-alloca.bc");
        std::fs::write(&tmp, &bc).unwrap();
        let out = std::process::Command::new(dis).arg(&tmp).arg("-o").arg("-").output().unwrap();
        let _ = std::fs::remove_file(&tmp);
        assert!(out.status.success(), "llvm-dis failed: {}", String::from_utf8_lossy(&out.stderr));
        let txt = String::from_utf8_lossy(&out.stdout);
        assert!(txt.contains("alloca i32"), "missing alloca in:\n{txt}");
    }
}
