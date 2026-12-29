//! Global/flat memory accesses, raw buffer helpers, read/write marks, and page-table lowering.

use super::*;

impl<'a> Lower<'a> {
    /// A global memory access (`global_*`): loads from the program's
    /// constant table, from a root view at the address the title sets, or
    /// from title memory at an address the program computes; stores and
    /// atomics through a root view.
    pub(super) fn flat(&mut self, inst: &Inst, b: usize, i: usize) -> Result<(), Why> {
        let Fields::Flat { dst, cache, .. } = &inst.fields else {
            unreachable!()
        };
        let name = inst.name();
        if !name.starts_with("global_load_") {
            return self.flat_write(inst, b, i);
        }
        if let Some(done) = self.query_load(inst, b, i) {
            return done;
        }
        let coherent = cache.glc || self.device_sync;
        let rest = &name["global_load_".len()..];
        let (n, sub) = match rest {
            "dword" => (1, None),
            "dwordx2" => (2, None),
            "dwordx3" => (3, None),
            "dwordx4" => (4, None),
            "ubyte" => (1, Some((8, false))),
            "sbyte" => (1, Some((8, true))),
            "ushort" => (1, Some((16, false))),
            "sshort" => (1, Some((16, true))),
            _ => return Err(name),
        };
        let a = *self
            .scalar
            .get(&(b, i))
            .ok_or("an untracked global address")?;
        let guard = self.guard(b, i)?;
        let Some(Operand::Vector { reg, .. }) = *dst else {
            return Err("a global load result");
        };
        let c = self.cur;
        let bytes = sub.map_or(4 * n, |(width, _)| width / 8);
        let (h, off) = if a.param == MEMORY {
            let (lo, hi) = self.global_address(inst)?;
            let (h, off) = self.memory(lo, hi, bytes, false, coherent, guard);
            (Some(h), off)
        } else {
            let mut off = self.s.m.i32(a.offset);
            if let Some(d) = a.dynamic {
                let d = self.i32_of(d)?;
                off = self.s.m.bin(c, Bin::Add, off, d);
            }
            if a.param == CODE {
                (None, off)
            } else {
                let src = Source::Built {
                    address: a,
                    bits: 0,
                    words: [0, 0],
                };
                let props = if coherent {
                    (11 | 0x1000 | 0x4000, 0)
                } else {
                    (11, 0)
                };
                let (h, off) =
                    self.raw_view((b, i), &src, off, bytes, props, false, coherent, guard)?;
                (Some(h), off)
            }
        };
        let c = self.cur;
        let dword = |l: &mut Self, byte: V| -> Result<V, Why> {
            match h {
                None => l.code_dword(byte),
                Some(h) => {
                    let c = l.cur;
                    let (u, mask, al) = (l.s.m.undef(l.s.t.i32), l.s.m.i8(1), l.s.m.i32(4));
                    let r = l.raw_buffer_load(c, &[h, byte, u, mask, al]);
                    let x = l.s.m.extract(c, r, 0);
                    Ok(l.as_int(x))
                }
            }
        };
        // Mac (`Mac::wide_loads`): the dwords of the load four a call.
        if let (None, Some(h), true) = (sub, h, n > 1 && self.x.mac.wide_loads) {
            for (k, x) in self.wide_dwords(h, off, n).into_iter().enumerate() {
                self.write(inst, Reg::V(reg + k as u8), x, guard);
            }
            return Ok(());
        }
        for k in 0..n {
            let x = match sub {
                None => {
                    let four = self.s.m.i32(4 * k);
                    let at = self.s.m.bin(c, Bin::Add, off, four);
                    dword(self, at)?
                }
                Some((width, signed)) => {
                    // shortcut: the field is taken not to cross a dword.
                    let (not3, three) = (self.s.m.i32(!3), self.s.m.i32(3));
                    let at = self.s.m.bin(c, Bin::And, off, not3);
                    let w = dword(self, at)?;
                    let byte = self.s.m.bin(c, Bin::And, off, three);
                    let sh = self.s.m.bin(c, Bin::Shl, byte, three);
                    let x = self.s.m.bin(c, Bin::LShr, w, sh);
                    let left = self.s.m.i32(32 - width);
                    let x = self.s.m.bin(c, Bin::Shl, x, left);
                    self.s
                        .m
                        .bin(c, if signed { Bin::AShr } else { Bin::LShr }, x, left)
                }
            };
            self.write(inst, Reg::V(reg + k as u8), x, guard);
        }
        Ok(())
    }

    /// The 64-bit address a `global_*` instruction accesses in each lane:
    /// its SGPR pair plus its VGPR offset, or its VGPR pair, plus its
    /// immediate; the high dword cut to address bits 32-47.
    pub(super) fn global_address(&mut self, inst: &Inst) -> Result<(V, V), Why> {
        const WHY: Why = "a global address";
        let Fields::Flat {
            addr: Some(Operand::Vector { reg, .. }),
            saddr,
            offset,
            ..
        } = inst.fields
        else {
            return Err(WHY);
        };
        let read = |l: &mut Self, r: Reg| -> Result<V, Why> {
            let v = inst.read(r).ok_or(WHY)?;
            l.i32_of(v)
        };
        let (lo, hi) = match saddr {
            Some(Operand::Scalar { code, .. }) if code != NULL => {
                let (lo, hi) = (read(self, Reg::S(code))?, read(self, Reg::S(code + 1))?);
                let x = read(self, Reg::V(reg))?;
                self.add64(lo, hi, x, false)
            }
            _ => (read(self, Reg::V(reg))?, read(self, Reg::V(reg + 1))?),
        };
        let k = self.s.m.i32(offset as i32 as u32);
        let (lo, hi) = self.add64(lo, hi, k, offset < 0);
        let mask = self.s.m.i32(0xFFFF);
        Ok((lo, self.s.m.bin(self.cur, Bin::And, hi, mask)))
    }

    /// A global store or atomic (`global_store_*`, `global_atomic_*`)
    /// through a root view at the address the title sets, or into title
    /// memory at an address the program computes.
    pub(super) fn flat_write(&mut self, inst: &Inst, b: usize, i: usize) -> Result<(), Why> {
        let Fields::Flat {
            dst, data, cache, ..
        } = &inst.fields
        else {
            unreachable!()
        };
        let name = inst.name();
        let a = *self
            .scalar
            .get(&(b, i))
            .ok_or("an untracked global address")?;
        if a.param == CODE {
            return Err("a global store into the code");
        }
        let n = match name.strip_prefix("global_store_") {
            None => 1,
            Some("dword") => 1,
            Some("dwordx2") => 2,
            Some("dwordx3") => 3,
            Some("dwordx4") => 4,
            Some(_) => return Err(name),
        };
        // DXIL atomic operations: add, and, or, xor, signed and unsigned min
        // and max, exchange; subtraction adds the negation. A float minimum
        // or maximum is the signed integer one where the value is positive
        // and the reversed unsigned one where negative (IEEE order of the
        // bits), as two atomics, each a no-op in the lanes the other serves.
        let ops: Option<&[(u32, u32)]> = match name.strip_prefix("global_atomic_") {
            None => None,
            Some("add" | "sub") => Some(&[(0, 0)]),
            Some("and") => Some(&[(1, 0)]),
            Some("or") => Some(&[(2, 0)]),
            Some("xor") => Some(&[(3, 0)]),
            Some("smin") => Some(&[(4, 0)]),
            Some("smax") => Some(&[(5, 0)]),
            Some("umin") => Some(&[(6, 0)]),
            Some("umax") => Some(&[(7, 0)]),
            Some("swap") => Some(&[(8, 0)]),
            Some("fmin") if !cache.glc => Some(&[(4, i32::MAX as u32), (7, 0)]),
            Some("fmax") if !cache.glc => Some(&[(5, i32::MIN as u32), (6, u32::MAX)]),
            Some(_) => return Err(name),
        };
        if ops.is_none() && !name.starts_with("global_store_") {
            return Err(name);
        }
        let guard = self.guard(b, i)?;
        let c = self.cur;
        let d = data.as_ref().ok_or("global store data")?;
        let vals = self.vgprs(inst, d, n)?;
        let coherent = (ops.is_none() && cache.glc) || self.device_sync;
        let coh = if coherent { 0x4000 } else { 0 };
        let (memory, root) = if a.param == MEMORY {
            (Some(self.global_address(inst)?), None)
        } else {
            let mut off = self.s.m.i32(a.offset);
            if let Some(d) = a.dynamic {
                let d = self.i32_of(d)?;
                off = self.s.m.bin(c, Bin::Add, off, d);
            }
            let src = Source::Built {
                address: a,
                bits: 0,
                words: [0, 0],
            };
            match self.root_address(&src) {
                Some((lo, hi)) => {
                    // As `raw_view`, looked up inside the guard below.
                    let (lo, hi) = self.add64(lo, hi, off, false);
                    let mask = self.s.m.i32(0xFFFF);
                    (Some((lo, self.s.m.bin(self.cur, Bin::And, hi, mask))), None)
                }
                None => {
                    let h = self.handle((b, i), &src, false, (11 | 0x1000 | coh, 0))?;
                    let off = match self.root_view_offset(&src) {
                        Some(at) => self.s.m.bin(self.cur, Bin::Add, off, at),
                        None => off,
                    };
                    (None, Some((h, off)))
                }
            }
        };
        let (iu, void) = (self.s.m.undef(self.s.t.i32), self.s.t.void);
        // Title memory is looked up (and its pages marked written) only in
        // the lanes that write.
        let at = self.begin_guarded(guard);
        let (h, off) = match (memory, root) {
            (Some((lo, hi)), _) => self.memory(lo, hi, 4 * u32::from(n), true, coherent, None),
            (_, Some(r)) => r,
            _ => unreachable!(),
        };
        if name.starts_with("global_store_") {
            let mut args = vec![h, off, iu];
            args.extend(&vals);
            args.resize(3 + 4, iu);
            args.push(self.s.m.i8((1u8 << n) - 1));
            args.push(self.s.m.i32(4));
            self.s
                .op(self.cur, "rawBufferStore.i32", Attr::NoUnwind, void, 140, &args);
            let bytes = self.s.m.i32(4 * u32::from(n));
            self.mark_view_write(h, off, bytes, None);
            self.end_guarded(at, &[]);
            return Ok(());
        }
        let ops = ops.expect("an atomic");
        let mut x = vals[0];
        let c = self.cur;
        if name == "global_atomic_sub" {
            let zero = self.s.m.i32(0);
            x = self.s.m.bin(c, Bin::Sub, zero, x);
        }
        let negative = {
            let zero = self.s.m.i32(0);
            self.s.m.cmp(c, pred::SLT, x, zero)
        };
        let returned = match *dst {
            Some(Operand::Vector { reg, .. }) if cache.glc => Some(reg),
            _ => None,
        };
        if self.device_sync && returned.is_some() {
            self.barrier_with(self.cur, 2);
        }
        let mut first = None;
        for (k, &(op, neutral)) in ops.iter().enumerate() {
            let value = if ops.len() == 1 {
                x
            } else {
                let n = self.s.m.i32(neutral);
                // The first serves positive values, the second negative ones.
                if k == 0 {
                    self.s.m.select(self.cur, negative, n, x)
                } else {
                    self.s.m.select(self.cur, negative, x, n)
                }
            };
            let op = self.s.m.i32(op);
            let r = self.atomic_bin_op(self.cur, &[h, op, off, iu, iu, value]);
            first.get_or_insert(r);
        }
        if self.device_sync && returned.is_some() {
            self.barrier_with(self.cur, 2);
        }
        let bytes = self.s.m.i32(4);
        self.mark_view_write(h, off, bytes, None);
        let zero = self.s.m.i32(0);
        let r = self.end_guarded(at, &[(first.expect("an atomic"), zero)])[0];
        if let Some(reg) = returned {
            self.write(inst, Reg::V(reg), r, guard);
        }
        Ok(())
    }

    /// The dword at byte `at` of raw buffer `h`.
    pub(super) fn raw_dword(&mut self, h: V, at: V) -> V {
        let c = self.cur;
        let (u, mask, al) = (self.s.m.undef(self.s.t.i32), self.s.m.i8(1), self.s.m.i32(4));
        let r = self.raw_buffer_load(c, &[h, at, u, mask, al]);
        let x = self.s.m.extract(c, r, 0);
        self.as_int(x)
    }

    /// The dwords at byte `at` and `at + 4` of raw buffer `h`, in one load.
    pub(super) fn raw_pair(&mut self, h: V, at: V) -> (V, V) {
        let c = self.cur;
        let u = self.s.m.undef(self.s.t.i32);
        let (mask, al) = (self.s.m.i8(3), self.s.m.i32(4));
        let r = self.raw_buffer_load(c, &[h, at, u, mask, al]);
        let (a, b) = (self.s.m.extract(c, r, 0), self.s.m.extract(c, r, 1));
        (self.as_int(a), self.as_int(b))
    }

    /// Whether stores and atomics through heap buffer views set write marks
    /// (module notes, "Write marks"): [`Parts::view_marks`] without
    /// [`Mac::no_write_marks`].
    pub(crate) fn write_marks(&self) -> bool {
        self.x.view_marks && !self.x.mac.no_write_marks
    }

    /// Whether image reads of texture views taken from the heap set read
    /// marks (module notes, "Read marks"): [`Parts::view_marks`] without
    /// [`Mac::no_read_marks`].
    pub(crate) fn read_marks(&self) -> bool {
        self.x.view_marks && !self.x.mac.no_read_marks
    }

    /// Marks the pages a write of `bytes` bytes at byte `x` of the unordered
    /// buffer view `h` touches, in the lanes `guard` lets through (module
    /// notes, "Write marks"): the bits of its first and last byte, set only
    /// where still clear (both read in one word when they share it, as they
    /// nearly always do). Nothing for handles that are no heap view, or
    /// without [`Parts::view_marks`].
    pub(super) fn mark_view_write(&mut self, h: V, x: V, bytes: V, guard: Option<V>) {
        if !self.write_marks() {
            return;
        }
        let Some(&index) = self.s.view_index.get(&h) else {
            return;
        };
        #[cfg(test)]
        MARK_SITES.with(|m| {
            let mut x = m.get();
            x[4] += 1;
            m.set(x);
        });
        let k = |l: &mut Self, v: u32| l.s.m.i32(v);
        let table = self.s.view_marks_handle();
        let c = self.cur;
        let eight = k(self, 8);
        let at = self.s.m.bin(c, Bin::Mul, index, eight);
        let (base, phase) = self.raw_pair(table, at);
        let none = k(self, super::super::VIEW_MARK_NONE);
        let valid = self.s.m.cmp(c, pred::NE, base, none);
        let active = match guard {
            Some(g) => self.s.m.bin(c, Bin::And, g, valid),
            None => valid,
        };
        let first = self.s.m.bin(c, Bin::Add, phase, x);
        let (zero, one) = (k(self, 0), k(self, 1));
        let nonempty = self.s.m.cmp(c, pred::NE, bytes, zero);
        let span = self.s.m.bin(c, Bin::Sub, bytes, one);
        let span = self.s.m.select(c, nonempty, span, zero);
        let last = self.s.m.bin(c, Bin::Add, first, span);
        let (k16, cap) = (k(self, 16), k(self, super::super::VIEW_WRITE_BITS - 1));
        let (k5, k2, k31) = (k(self, 5), k(self, 2), k(self, 31));
        // Each byte's page bit, and its bitmap dword's byte offset and mask.
        let mut bits = Vec::new();
        for byte in [first, last] {
            let page = self.s.m.bin(c, Bin::LShr, byte, k16);
            let n = self.s.m.bin(c, Bin::Add, base, page);
            let over = self.s.m.cmp(c, pred::IUGT, n, cap);
            let n = self.s.m.select(c, over, cap, n);
            let word = self.s.m.bin(c, Bin::LShr, n, k5);
            let word = self.s.m.bin(c, Bin::Shl, word, k2);
            let bit = self.s.m.bin(c, Bin::And, n, k31);
            bits.push((word, self.s.m.bin(c, Bin::Shl, one, bit)));
        }
        let [(word, first_bit), (last_word, last_bit)] = [bits[0], bits[1]];
        // In bounds for any lane (the bit is capped), so read before the
        // guard; most writes find their pages marked: a load, not an atomic.
        let bitmap = self.s.view_writes_handle();
        let old = self.raw_dword(bitmap, word);
        let together = self.s.m.cmp(c, pred::EQ, word, last_word);
        let also = self.s.m.select(c, together, last_bit, zero);
        let want = self.s.m.bin(c, Bin::Or, first_bit, also);
        let set = self.s.m.bin(c, Bin::And, old, want);
        let clear = self.s.m.cmp(c, pred::NE, set, want);
        let apart = self.s.m.cmp(c, pred::NE, word, last_word);
        let more = self.s.m.bin(c, Bin::Or, clear, apart);
        let go = self.s.m.bin(c, Bin::And, active, more);
        let outer = self.begin_guarded(Some(go));
        let iu = self.s.m.undef(self.s.t.i32);
        // Operation 2 is OR; setting a set bit again changes nothing.
        self.atomic_bin_op(self.cur, &[bitmap, k2, word, iu, iu, want]);
        // A write across two bitmap dwords: the last byte's is its own.
        let inner = self.begin_guarded(Some(apart));
        self.atomic_bin_op(self.cur, &[bitmap, k2, last_word, iu, iu, last_bit]);
        self.end_guarded(inner, &[]);
        self.end_guarded(outer, &[]);
    }

    /// The byte stride of the buffer view at heap index `index`, from the
    /// view-stride table (`t`[`VIEW_STRIDES`]).
    pub(super) fn stride_at(&mut self, index: V) -> V {
        let word = self.view_word(index);
        let bits = self.s.m.i32(VIEW_STRIDE_BITS);
        self.s.m.bin(self.cur, Bin::And, word, bits)
    }

    /// The gap of the typed buffer view a handle names, in elements, from
    /// the view-stride table; `None` unless the shader is built with
    /// `Options::typed_gap` and the handle's heap index is known.
    pub(super) fn view_gap(&mut self, h: V) -> Option<V> {
        if !self.x.mac.typed_gap {
            return None;
        }
        let index = *self.s.view_index.get(&h)?;
        let word = self.view_word(index);
        let c = self.cur;
        let shift = self.s.m.i32(VIEW_GAP_SHIFT);
        let bits = self.s.m.i32(VIEW_GAP_BITS);
        let moved = self.s.m.bin(c, Bin::LShr, word, shift);
        Some(self.s.m.bin(c, Bin::And, moved, bits))
    }

    /// `element` as the native texture buffer view of the typed view `h`
    /// counts it: its gap further in ([`Lower::view_gap`]).
    pub(super) fn gapped(&mut self, h: V, element: V) -> V {
        match self.view_gap(h) {
            Some(gap) => self.s.m.bin(self.cur, Bin::Add, element, gap),
            None => element,
        }
    }

    /// Dword `index` of the view-stride table: the stride and the format
    /// kind bits ([`VIEW_INTEGER`], [`VIEW_SIGNED`]).
    pub(super) fn view_word(&mut self, index: V) -> V {
        let c = self.cur;
        let four = self.s.m.i32(4);
        let at = self.s.m.bin(c, Bin::Mul, index, four);
        let table = self.s.root_srv_handle(VIEW_STRIDES);
        self.raw_dword(table, at)
    }

    /// Whether the typed buffer view a handle names has an integer format,
    /// and whether a signed one, from the view-stride table; `None` if the
    /// handle's heap index is not known.
    pub(super) fn integer_view(&mut self, h: V) -> Option<(V, V)> {
        let index = *self.s.view_index.get(&h)?;
        let word = self.view_word(index);
        let c = self.cur;
        let zero = self.s.m.i32(0);
        let [int, signed] = [VIEW_INTEGER, VIEW_SIGNED].map(|bit| {
            let bit = self.s.m.i32(bit);
            let x = self.s.m.bin(c, Bin::And, word, bit);
            self.s.m.cmp(c, pred::NE, x, zero)
        });
        Some((int, signed))
    }

    /// Title memory at a raw GPU address (decision 0005: the unified-memory
    /// item). Every access to an address the program computes goes through
    /// here: scalar and global loads, stores and atomics, the BVH node
    /// fetch, and in a program that uses title memory its root SRVs and UAVs
    /// ([`Self::raw_view`]). `(hi:lo)` is the 64-bit address of the access's
    /// first byte (`hi` holds bits 32-47), `bytes` its size, `write` whether
    /// it stores or does atomics, `active` the lanes that access (`None`:
    /// all; the others look up but mark nothing). Returns a raw buffer handle
    /// (read-write with `write`) and the address's byte offset in it; the
    /// access's dwords follow at `+ 4k`. Memory no host copy holds is the
    /// null view: reads give 0, writes are dropped. Contract (`emit` "Title
    /// memory"): a page table in the root SRV `t0` of
    /// [`super::super::shader::MEMORY_SPACE`]; the root UAV `u0` there takes a bit
    /// per page written and per page or 256 MiB region missed. May end in a
    /// new block: callers take [`Lower::cur`] afresh.
    // shortcut: one lookup per access, so its bytes are taken to lie in one
    // host copy of title memory (any access within a 64 KiB page does);
    // with `Mac::cross_page_reads` a read's next page is looked up (`pages`).
    pub(crate) fn memory(
        &mut self,
        lo: V,
        hi: V,
        bytes: u32,
        write: bool,
        coherent: bool,
        active: Option<V>,
    ) -> (V, V) {
        let e = self.memory_entry(lo, hi, write, coherent);
        let c = self.cur;
        // Writes always mark (written or missed pages), reads only misses.
        let marks = match (write, active) {
            (true, Some(a)) => Some(a),
            (true, None) => None,
            (false, Some(a)) => Some(self.s.m.bin(c, Bin::And, e.miss, a)),
            (false, None) => Some(e.miss),
        };
        // A miss marks its page's entry, or with no block its region's
        // level-1 index (bits 0-4095, block 0's entries, which no copy has).
        let missed = self.memory_mark_index(e.entry, e.block, e.l1);
        let first = self.s.m.select(c, e.miss, missed, e.entry);
        let bitmap = self.s.memory_dirty_handle();
        if write {
            self.mark_memory_bit_if_clear(bitmap, first, marks);
        } else {
            let at = self.begin_guarded(marks);
            self.mark_memory_bit(bitmap, first);
            self.end_guarded(at, &[]);
        }
        if write && bytes > 1 {
            // A multi-byte write crossing a 64 KiB boundary can enter another
            // 256 MiB region or cross 4 GiB, so look up its last byte in the
            // page table rather than offsetting `e.entry`.
            let c = self.cur;
            let k = |l: &mut Self, x: u32| l.s.m.i32(x);
            let (last, k16, mask) = (k(self, bytes - 1), k(self, 16), k(self, 0xFFFF));
            let (end_lo, end_hi) = self.add64(lo, hi, last, false);
            let end_hi = self.s.m.bin(c, Bin::And, end_hi, mask);
            let a = self.s.m.bin(c, Bin::LShr, lo, k16);
            let b = self.s.m.bin(c, Bin::LShr, end_lo, k16);
            let crossed = self.s.m.cmp(c, pred::NE, a, b);
            let t = self.s.m.bool(true);
            let not_miss = self.s.m.bin(c, Bin::Xor, e.miss, t);
            let mut cross = self.s.m.bin(c, Bin::And, not_miss, crossed);
            if let Some(a) = active {
                cross = self.s.m.bin(c, Bin::And, cross, a);
            }
            let at = self.begin_guarded(Some(cross));
            let (entry2, block2, l1_2) = self.memory_page(end_lo, end_hi);
            let second = self.memory_mark_index(entry2, block2, l1_2);
            self.mark_memory_bit(bitmap, second);
            self.end_guarded(at, &[]);
        }
        if !write && bytes > 4 && self.x.mac.cross_page_reads && !self.pages.one_page {
            self.page_tail(lo, hi, bytes, e.handle, e.offset, active);
        }
        (e.handle, e.offset)
    }

    /// Bitmap bit for a page-table lookup: `l1` in block 0 when the 256 MiB
    /// region has no block, otherwise `entry`.
    pub(super) fn memory_mark_index(&mut self, entry: V, block: V, l1: V) -> V {
        let c = self.cur;
        let zero = self.s.m.i32(0);
        let empty = self.s.m.cmp(c, pred::EQ, block, zero);
        self.s.m.select(c, empty, l1, entry)
    }

    /// Sets bit `n` in the title-memory dirty bitmap `bitmap`.
    pub(super) fn mark_memory_bit(&mut self, bitmap: V, n: V) {
        let c = self.cur;
        let k2 = self.s.m.i32(2);
        let iu = self.s.m.undef(self.s.t.i32);
        let (word, bit) = self.memory_bit(n);
        // Operation 2 is OR.
        self.atomic_bin_op(c, &[bitmap, k2, word, iu, iu, bit]);
    }

    /// Sets bit `n` in `bitmap` in the lanes `guard` lets through (`None`:
    /// all), with an atomic only where a load finds it clear: most stores
    /// find their page marked. A lane that reads a stale 0 only ORs again.
    pub(super) fn mark_memory_bit_if_clear(&mut self, bitmap: V, n: V, guard: Option<V>) {
        let c = self.cur;
        let (k2, zero) = (self.s.m.i32(2), self.s.m.i32(0));
        let (word, bit) = self.memory_bit(n);
        // Read in every lane: out of the bitmap reads 0, an index the
        // atomic then drops.
        let old = self.raw_dword(bitmap, word);
        let set = self.s.m.bin(c, Bin::And, old, bit);
        let mut clear = self.s.m.cmp(c, pred::EQ, set, zero);
        if let Some(g) = guard {
            clear = self.s.m.bin(c, Bin::And, clear, g);
        }
        let at = self.begin_guarded(Some(clear));
        let iu = self.s.m.undef(self.s.t.i32);
        self.atomic_bin_op(self.cur, &[bitmap, k2, word, iu, iu, bit]);
        self.end_guarded(at, &[]);
    }

    /// The byte offset of the bitmap dword holding bit `n`, and the bit's
    /// mask in it.
    pub(super) fn memory_bit(&mut self, n: V) -> (V, V) {
        let c = self.cur;
        let k = |l: &mut Self, x: u32| l.s.m.i32(x);
        let (k5, k31, k2, one) = (k(self, 5), k(self, 31), k(self, 2), k(self, 1));
        let word = self.s.m.bin(c, Bin::LShr, n, k5);
        let word = self.s.m.bin(c, Bin::Shl, word, k2);
        let bit = self.s.m.bin(c, Bin::And, n, k31);
        (word, self.s.m.bin(c, Bin::Shl, one, bit))
    }

    /// The level-2 page-table index, block, and level-1 index of title
    /// address `(hi:lo)` (`block == 0` when the 256 MiB region has no block).
    pub(super) fn memory_page(&mut self, lo: V, hi: V) -> (V, V, V) {
        let c = self.cur;
        let map = self.s.memory_handle();
        let k = |l: &mut Self, x: u32| l.s.m.i32(x);
        // Level 1: (hi:lo) >> 28, 4096 entries for 40-bit addresses.
        let (k4, k28, k256) = (k(self, 4), k(self, 28), k(self, 256));
        let top = self.s.m.bin(c, Bin::Shl, hi, k4);
        let low = self.s.m.bin(c, Bin::LShr, lo, k28);
        let l1 = self.s.m.bin(c, Bin::Or, top, low);
        let inside = self.s.m.cmp(c, pred::IULT, hi, k256);
        let zero = k(self, 0);
        let l1 = self.s.m.select(c, inside, l1, zero);
        let two = k(self, 2);
        let at = self.s.m.bin(c, Bin::Shl, l1, two);
        let block = self.raw_dword(map, at);
        let block = self.s.m.select(c, inside, block, zero);
        // Level 2: block b holds 4096 entries of two dwords after level 1.
        let (k16, k12, mask) = (k(self, 16), k(self, 12), k(self, 0xFFF));
        let page = self.s.m.bin(c, Bin::LShr, lo, k16);
        let page = self.s.m.bin(c, Bin::And, page, mask);
        let entry = self.s.m.bin(c, Bin::Shl, block, k12);
        let entry = self.s.m.bin(c, Bin::Or, entry, page);
        (entry, block, l1)
    }

    /// [`Self::memory`]'s lookup in the page table.
    pub(super) fn memory_entry(&mut self, lo: V, hi: V, write: bool, coherent: bool) -> MemoryEntry {
        let (entry, block, l1) = self.memory_page(lo, hi);
        let c = self.cur;
        let map = self.s.memory_handle();
        let k = |l: &mut Self, x: u32| l.s.m.i32(x);
        let (k3, first) = (k(self, 3), k(self, 4096 * 4));
        let at = self.s.m.bin(c, Bin::Shl, entry, k3);
        let at = self.s.m.bin(c, Bin::Add, at, first);
        // The entry's two dwords in one load: view, then start.
        let (u, mask, al) = (self.s.m.undef(self.s.t.i32), self.s.m.i8(3), k(self, 4));
        let r = self.raw_buffer_load(c, &[map, at, u, mask, al]);
        let [view, start] = [0, 1].map(|j| {
            let x = self.s.m.extract(c, r, j);
            self.as_int(x)
        });
        let null = self.memory_null();
        let miss = self.s.m.cmp(c, pred::EQ, view, null);
        // Views come in pairs: the raw SRV, then the raw UAV of one copy.
        // Globally coherent reads also use the UAV with `IsGloballyCoherent`
        // (`0x4000`) so they bypass non-coherent per-core read caches.
        let (view, props) = if write || coherent {
            let one = k(self, 1);
            let coh = if coherent { 0x4000 } else { 0 };
            (self.s.m.bin(c, Bin::Add, view, one), (11 | 0x1000 | coh, 0))
        } else {
            (view, (11, 0))
        };
        let handle = self.s.heap_handle(c, view, false, true, props);
        // Pages written here are marked in the page table's bitmap.
        self.s.view_index.remove(&handle);
        MemoryEntry {
            handle,
            offset: self.s.m.bin(c, Bin::Sub, lo, start),
            entry,
            block,
            l1,
            miss,
        }
    }

    /// Block 0's first entry in the page table, the null pair's view: no
    /// copy holds a page whose entry names it. The same for every access,
    /// so read once, in the entry block.
    pub(super) fn memory_null(&mut self) -> V {
        if let Some(null) = self.memory_null {
            return null;
        }
        let map = self.s.memory_handle();
        let b = self.s.entry;
        let u = self.s.m.undef(self.s.t.i32);
        let (mask, al, first) = (self.s.m.i8(1), self.s.m.i32(4), self.s.m.i32(4096 * 4));
        let r = self.raw_buffer_load(b, &[map, first, u, mask, al]);
        let x = self.s.m.extract(b, r, 0);
        let null = self.s.m.cast(b, Cast::Bitcast, x, self.s.t.i32);
        self.memory_null = Some(null);
        null
    }
}
