//! A ray that is only asked whether it meets something may stop at the first thing it meets.
//!
//! The console's programs mostly say so themselves. Some do not, and then the whole way is searched
//! for the nearest hit, of which nobody asks anything.

use std::collections::HashMap;

use super::bitcode::{AirModule, Op, V};

const RAY: &str = "_intersection_query.instancing.triangle_data";

#[derive(Default)]
struct Asked {
    starts: Vec<u32>,
    about_the_hit: bool,
}

/// Whether the answer stays the same whichever hit of the ray it is taken from.
fn is_the_same_for_every_hit(question: &str) -> bool {
    matches!(question, "air.allocate" | "air.next" | "air.get_committed_intersection_type")
}

pub(super) fn stop_at_the_first_hit(air: &mut AirModule) {
    let mut rays: HashMap<V, Asked> = HashMap::new();
    for &id in air.blocks.iter().flat_map(|block| &block.body) {
        let Op::Call { func, args } = &air.inst(id).op else { continue };
        let Some(question) = air.funcs()[*func as usize].name.strip_suffix(RAY) else { continue };
        let Some(&ray) = args.first() else { continue };
        let asked = rays.entry(ray).or_default();
        if question == "air.reset" {
            asked.starts.push(id);
        } else {
            asked.about_the_hit |= !is_the_same_for_every_hit(question);
        }
    }
    let stops = air.c_i1(true);
    for start in rays.into_values().filter(|asked| !asked.about_the_hit).flat_map(|asked| asked.starts) {
        if let Op::Call { args, .. } = &mut air.inst_mut(start).op
            && let Some(at_the_first) = args.last_mut()
        {
            *at_the_first = stops;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether a ray of which `questions` are asked stops at the first hit afterwards.
    fn stops(questions: &[&str]) -> bool {
        let mut air = AirModule::new();
        let (word, truth) = (air.i32(), air.i1());
        air.define_entry("main", vec![word]);
        let block = air.add_block();
        let (ray, no) = (V::Arg(0), air.c_i1(false));
        let mut call = |air: &mut AirModule, question: &str, args: Vec<V>| {
            let params = if args.len() == 2 { vec![word, truth] } else { vec![word] };
            let func = air.declare_fn(&format!("{question}{RAY}"), word, params, 1);
            air.emit(block, word, Op::Call { func, args })
        };
        let start = call(&mut air, "air.reset", vec![ray, no]);
        for question in questions {
            call(&mut air, question, vec![ray]);
        }
        stop_at_the_first_hit(&mut air);
        let V::Inst(start) = start else { panic!("no call") };
        let Op::Call { args, .. } = &air.inst(start).op else { panic!("no call") };
        air.const_int(args[1]).is_some_and(|stops| stops != 0)
    }

    #[test]
    fn only_a_ray_nobody_asks_for_its_hit_stops_early() {
        assert!(stops(&["air.next", "air.get_committed_intersection_type"]));
        assert!(!stops(&["air.next", "air.get_committed_intersection_type", "air.get_committed_distance"]));
        assert!(!stops(&["air.next", "air.get_candidate_triangle_distance", "air.commit_triangle_intersection"]));
    }
}
