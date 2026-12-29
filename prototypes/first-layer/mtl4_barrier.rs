//! First piece of sga on Metal 4: resource states of the engine -> stage barriers (SGA-LAYER-SPEC.md sections 2, 11, 16 and 58). Pure rules, no Metal calls, not live yet.
//! Test: `layer/test.sh`.
//! Metal has no layouts and its barriers order only stages where work was really encoded: they do not chain through an empty stage. So "state before, state after" is not always enough (rare in real frames, see section 58). Each part of a resource also remembers who wrote it last and who already waited for that.
#[allow(dead_code)]
mod abi { include!("sga_abi.rs"); }
/// MTLStages.
pub type Stages = u64;
pub const VERTEX: Stages = 1; pub const FRAGMENT: Stages = 1 << 1; pub const OBJECT: Stages = 1 << 3; pub const MESH: Stages = 1 << 4;
pub const DISPATCH: Stages = 1 << 27; pub const BLIT: Stages = 1 << 28; pub const ACCELERATION: Stages = 1 << 29;
/// Everything before rasterisation.
pub const GEOMETRY: Stages = VERTEX | OBJECT | MESH;
pub const EVERYTHING: Stages = GEOMETRY | FRAGMENT | DISPATCH | BLIT | ACCELERATION;
/// "Not in use": the contents may be lost, the memory may get another owner.
pub const UNUSED: u8 = 0x1c;
/// D3D12 sync bits -> stages where Metal does that work. Targets are read and written in the fragment stage; a resolve is a render pass; indirect arguments are read by whatever runs them.
fn stages_of(sync: u32) -> Stages {
    const MAP: [(u32, Stages); 13] = [(0x1, EVERYTHING), (0x2, GEOMETRY | FRAGMENT), (0x4, GEOMETRY), (0x8, GEOMETRY), (0x10, FRAGMENT), (0x20, FRAGMENT), (0x40, FRAGMENT), (0x80, DISPATCH), (0x100, DISPATCH), (0x200, BLIT), (0x400, FRAGMENT), (0x800, GEOMETRY | DISPATCH), (0x1000, GEOMETRY | FRAGMENT | DISPATCH)];
    MAP.iter().filter(|m| sync & m.0 != 0).fold(0, |s, m| s | m.1)
}
/// Access bits that write: unordered access, target, depth, copy and resolve destination. 0 is "common": anything.
fn writes(access: u32) -> bool { access == 0 || access & (0x8 | 0x10 | 0x20 | 0x400 | 0x1000) != 0 }
/// What a state means: stages and whether it writes. None: no work can use it (0x16, 0x1C).
pub fn meaning(state: u8, stencil: bool) -> Option<(Stages, bool)> {
    let (sync, access, _) = abi::STATES.get(usize::from(state))?;
    let p = usize::from(stencil);
    (sync[p] != 0).then(|| (stages_of(sync[p]), writes(access[p])))
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Barrier { pub after: Stages, pub before: Stages, /** MTL4VisibilityOptionResourceAlias is needed: the memory had another owner. */ pub alias: bool }
impl Barrier {
    pub fn is_none(&self) -> bool { self.after == 0 || self.before == 0 }
    /// Several parts at one flush become one call. Never fewer waits than the parts need.
    pub fn join(&mut self, b: Barrier) { if !b.is_none() { self.after |= b.after; self.before |= b.before; self.alias |= b.alias; } }
}
/// One part (mip, layer, plane) of a resource. All zero: never used.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Part {
    /// Stages of the last write.
    writer: Stages,
    /// Stages that may have read since.
    readers: Stages,
    /// Stages that already wait for the last write.
    waited: Stages,
    /// Older work that nobody ordered behind us for sure yet: kept until `worked`.
    carried: Stages,
    alias: bool,
}
impl Part {
    /// The part is about to be used in `state`. `only`: the stages the next command can use at all (a dispatch: DISPATCH), which narrows "all shading".
    pub fn enter(&mut self, state: u8, stencil: bool, only: Stages) -> Barrier {
        let Some((stages, writes)) = meaning(state, stencil) else { return Barrier::default() };
        let stages = if stages & only != 0 { stages & only } else { stages };
        let before_us = self.writer | self.carried;
        if writes {
            let after = before_us | self.readers;
            *self = Part { writer: stages, readers: 0, waited: 0, carried: after, alias: self.alias && after != 0 };
            let b = Barrier { after, before: stages, alias: self.alias };
            return if b.is_none() { Barrier::default() } else { b };
        }
        let need = stages & !self.waited;
        self.readers |= stages;
        if before_us == 0 || need == 0 { return Barrier::default(); }
        self.waited |= need;
        Barrier { after: before_us, before: need, alias: self.alias }
    }
    /// Work that writes this part was encoded: older work is now behind it.
    pub fn worked(&mut self) { self.carried = 0; self.alias = false; }
    /// State 0x1C: end of life. The stages the next owner of the memory has to wait for.
    pub fn end(&mut self) -> Stages { let all = self.writer | self.readers | self.carried; *self = Part::default(); all }
    /// The next owner takes the memory over from everything that `end` returned.
    pub fn take_over(&mut self, stages: Stages) { if stages != 0 { self.carried |= stages; self.alias = true; self.waited = 0; } }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_state_has_stages_unless_it_is_out_of_use() {
        for s in 0..35u8 { for p in [false, true] { assert_eq!(meaning(s, p).is_none(), matches!(s, 0x16 | UNUSED), "{s:#x}"); } }
        assert_eq!(meaning(0xe, false), Some((FRAGMENT, true)));
        assert_eq!(meaning(0x2, false), Some((DISPATCH, false)));
        assert_eq!(meaning(0x13, false), Some((GEOMETRY | FRAGMENT | DISPATCH, false)));
        // Depth test only, stencil write.
        assert_eq!((meaning(0x11, false).unwrap().1, meaning(0x11, true).unwrap().1), (false, true));
    }
    #[test]
    fn a_second_reader_waits_for_the_writer_not_for_the_first_reader() {
        let mut p = Part::default();
        assert!(p.enter(0xe, false, !0).is_none());
        p.worked();
        assert_eq!(p.enter(0x1, false, FRAGMENT), Barrier { after: FRAGMENT, before: FRAGMENT, alias: false });
        assert_eq!(p.enter(0x2, false, !0), Barrier { after: FRAGMENT, before: DISPATCH, alias: false });
        assert!(p.enter(0x1, false, DISPATCH).is_none(), "already waited");
    }
    /// Random lives of a part against a model that knows only what Metal promises: a barrier orders work encoded before it in its `after` stages before work encoded after it in its `before` stages, and nothing else but chains through real work.
    #[test]
    fn no_hazard_is_left_open() {
        let mut seed = 0x9e3779b97f4a7c15u64;
        let mut next = |n: u64| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed % n };
        let single = |s: Stages, r: u64| { let all: Vec<u32> = (0..64).filter(|b| s >> b & 1 != 0).collect(); 1u64 << all[r as usize % all.len()] };
        let (mut hazards, mut barriers) = (0u64, 0u64);
        for _ in 0..40_000 {
            let mut p = Part::default();
            // Work: time, stage, writes, set of works surely finished before it.
            let mut work: Vec<(usize, Stages, bool, u64)> = vec![];
            let mut sent: Vec<(usize, Barrier)> = vec![];
            for time in 0..14 {
                let state = next(35) as u8;
                if state == UNUSED { let s = p.end(); p.take_over(s); continue; }
                let only = [!0, DISPATCH, GEOMETRY | FRAGMENT][next(3) as usize];
                let Some((stages, writes)) = meaning(state, false) else { continue };
                let b = p.enter(state, false, only);
                if !b.is_none() { sent.push((time, b)); barriers += 1; }
                // Often a state is entered and nothing uses it.
                if next(3) == 0 { continue; }
                let stage = single(if stages & only != 0 { stages & only } else { stages }, next(64));
                let mut done = 0u64;
                for (i, w) in work.iter().enumerate() {
                    if sent.iter().any(|(at, b)| *at > w.0 && *at <= time && b.after & w.1 != 0 && b.before & stage != 0) { done |= 1 << i | w.3; }
                }
                for (i, w) in work.iter().enumerate() {
                    if w.2 || writes { hazards += 1; assert!(done >> i & 1 != 0, "{w:x?} and {stage:x} in state {state:#x} not ordered: {sent:x?}"); }
                }
                if writes { p.worked(); }
                work.push((time, stage, writes, done));
            }
        }
        assert!(hazards > 1_000_000 && barriers > 100_000, "{hazards} {barriers}");
    }
}
