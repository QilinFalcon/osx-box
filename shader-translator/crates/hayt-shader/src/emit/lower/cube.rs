//! The direction a cube lookup began with. The console samples a cube by a place on one of its faces, which the
//! program works out of a direction with `v_cubesc`, `v_cubetc`, `v_cubema` and `v_cubeid`. The host takes a direction,
//! so where a lookup's three coordinates come from one direction, it is given that one, and neither way is computed.
use super::*;
use crate::gfx10::Valu;

/// `v_mad_f32`/`v_mac_f32` add this to a face's coordinate, which then lies in [1, 2].
const ONE_AND_A_HALF: u32 = 0x3FC0_0000;

/// A source of an instruction that can be compared with that of another one: what the register holds, or the constant.
#[derive(PartialEq)]
enum Given {
    Register(Value),
    Constant(Operand),
}

/// The fields of an instruction that changes nothing about its result or its sources but by `abs` and `neg`.
fn plain<'i>(inst: &'i Inst, names: &[&str]) -> Option<&'i Valu> {
    let Fields::Valu(v) = &inst.fields else { return None };
    let is_plain = v.sdwa.is_none() && v.dpp.is_none() && !v.clamp && v.omod == 0 && v.opsel == 0;
    (is_plain && names.contains(&inst.name())).then_some(v)
}

fn source(inst: &Inst, v: &Valu, k: usize) -> Option<Given> {
    Some(match *v.src.get(k)? {
        Operand::Vector { reg, dwords: 1 } => Given::Register(inst.read(Reg::V(reg))?),
        Operand::Scalar { code, dwords: 1 } => Given::Register(inst.read(Reg::S(code))?),
        constant @ (Operand::Const(_) | Operand::Literal(_)) => Given::Constant(constant),
        _ => return None,
    })
}

fn register(inst: &Inst, v: &Valu, k: usize) -> Option<Value> {
    match source(inst, v, k)? {
        Given::Register(value) => Some(value),
        Given::Constant(_) => None,
    }
}

/// Whether two of the four instructions of a face are given the same direction.
fn of_one_direction(a: (&Inst, &Valu), b: (&Inst, &Valu)) -> bool {
    let same = |k| source(a.0, a.1, k).is_some_and(|of_a| source(b.0, b.1, k) == Some(of_a));
    (a.1.abs, a.1.neg) == (b.1.abs, b.1.neg) && (0..3).all(same)
}

impl<'a> Lower<'a> {
    /// Keeps the direction a `v_cubesc_f32` is given, for the lookups that use its result.
    pub(super) fn note_a_direction(&mut self, inst: &Inst, direction: [V; 3], guard: Option<V>) {
        if guard.is_none() && plain(inst, &["v_cubesc_f32"]).is_some() {
            self.directions.extend(inst.writes.iter().map(|&(_, value)| (value, direction)));
        }
    }

    /// What writes `v` in every lane that runs, if it is one of `names`.
    fn written_by(&self, v: Value, names: &[&str]) -> Option<(&'a Inst, &'a Valu)> {
        let (b, i, inst) = self.def_site(v)?;
        if self.x.st.guards[b][i].is_some() {
            return None;
        }
        Some((inst, plain(inst, names)?))
    }

    /// The `name` instruction and the `v_cubema_f32` of `x`, where `x` is `name / |v_cubema| + 1.5`.
    fn on_a_face(&self, x: Value, name: &str) -> Option<[(&'a Inst, &'a Valu); 2]> {
        let (inst, v) = self.written_by(x, &["v_mad_f32", "v_mac_f32"])?;
        if v.abs != 0 || v.neg != 0 {
            return None;
        }
        let added = if inst.name() == "v_mac_f32" {
            let Some(Operand::Vector { reg, .. }) = v.dst else { return None };
            inst.read(Reg::V(reg))?
        } else {
            register(inst, v, 2)?
        };
        if self.konst(&HashMap::new(), added) != Some(ONE_AND_A_HALF) {
            return None;
        }
        let factors = [register(inst, v, 0)?, register(inst, v, 1)?];
        [factors, [factors[1], factors[0]]].into_iter().find_map(|[coordinate, scale]| {
            let coordinate = self.written_by(coordinate, &[name])?;
            let (rcp, of) = self.written_by(scale, &["v_rcp_f32"])?;
            if of.abs != 1 || of.neg != 0 {
                return None;
            }
            Some([coordinate, self.written_by(register(rcp, of, 0)?, &["v_cubema_f32"])?])
        })
    }

    /// The direction the place `s`, `t` on the face `face` was worked out of, if all three come from one.
    pub(super) fn direction_before(&self, [s, t, face]: [Value; 3]) -> Option<[V; 3]> {
        let id = self.written_by(face, &["v_cubeid_f32"])?;
        let ([sc, across_s], [tc, across_t]) = (self.on_a_face(s, "v_cubesc_f32")?, self.on_a_face(t, "v_cubetc_f32")?);
        if ![across_s, tc, across_t, id].into_iter().all(|one| of_one_direction(sc, one)) {
            return None;
        }
        sc.0.writes.iter().find_map(|(_, value)| self.directions.get(value).copied())
    }
}
