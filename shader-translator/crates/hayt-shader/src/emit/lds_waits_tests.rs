//! Exhaustive two-half interleaving model tests for `lower::lds_waits`.

use std::collections::BTreeSet;

use super::lower::{self, lds_waits};
use crate::{ir, structure};

const S_ENDPGM: u32 = 0xBF81_0000;
const READ: [u32; 2] = [0xD8D8_0000, 0x0400_0000];
const STORE: [u32; 2] = [0xD834_0000, 0x0000_0300];
const ADD: [u32; 2] = [0xD800_0000, 0x0000_0300];
const SUB: [u32; 2] = [0xD804_0000, 0x0000_0300];
const OR: [u32; 2] = [0xD828_0000, 0x0000_0300];
const ADD_RETURNS: [u32; 2] = [0xD880_0000, 0x0500_0300];
const ALL: [[u32; 2]; 6] = [READ, STORE, ADD, SUB, OR, ADD_RETURNS];

type At = BTreeSet<(usize, usize)>;

fn built(words: &[u32]) -> (ir::Program, structure::Structured) {
    let code: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    let p = ir::build(&code, true, 16).unwrap();
    let st = structure::structure(&p).unwrap();
    (p, st)
}

fn line(accesses: &[[u32; 2]]) -> Vec<u32> {
    [accesses.as_flattened(), &[S_ENDPGM]].concat()
}

fn looped(before: &[[u32; 2]], body: &[u32], after: &[[u32; 2]]) -> Vec<u32> {
    let mut words = before.as_flattened().to_vec();
    words.push(0xBE80_0380);
    words.extend(body);
    words.push(0x8000_8100);
    words.push(0xBF0A_8300);
    words.push(0xBF85_0000 | u32::from(-(body.len() as i16 + 3) as u16));
    words.extend(after.as_flattened());
    words.push(S_ENDPGM);
    words
}

fn barriers(p: &ir::Program, st: &structure::Structured) -> (At, At) {
    let step = lower::barriers::in_step(p, st);
    let had = lower::barriers::split_wave_barriers(p, st).expect("ordered");
    let new = lds_waits::search(p, &step, &had).unwrap_or_else(|| had.clone());
    (had.into_iter().collect(), new.into_iter().collect())
}

#[derive(Clone, Copy, Debug)]
enum Step {
    Do(&'static str, usize),
    Meet,
}

fn trace(p: &ir::Program, at: &At) -> Vec<Step> {
    let (mut out, mut b, mut rounds) = (Vec::new(), 0, 0);
    loop {
        let insts = &p.blocks[b].insts;
        for i in 0..=insts.len() {
            let name = insts.get(i).map_or("", |inst| inst.name());
            if at.contains(&(b, i)) || name == "s_barrier" {
                out.push(Step::Meet);
            }
            if name.starts_with("ds_") {
                out.push(Step::Do(name, b * 100 + i));
            }
        }
        b = match p.blocks[b].exit.successors()[..] {
            [] => return out,
            [next] => next,
            [x, y, ..] => {
                rounds += 1;
                if rounds < 3 { x.min(y) } else { x.max(y) }
            }
        };
    }
}

fn meetings(p: &ir::Program, at: &At) -> usize {
    trace(p, at).iter().filter(|s| matches!(s, Step::Meet)).count()
}

type State = (u32, [Vec<u32>; 2]);

fn run((word, taken): &mut State, half: usize, name: &str, at: usize) {
    let own = half as u32 + 1;
    match name {
        "ds_read_b32" => taken[half].push(*word),
        "ds_write_b32" => *word = 1000 * own + at as u32,
        "ds_add_u32" => *word = word.wrapping_add(own),
        "ds_sub_u32" => *word = word.wrapping_sub(10 * own),
        "ds_or_b32" => *word |= own << 16,
        "ds_add_rtn_u32" => {
            taken[half].push(*word);
            *word = word.wrapping_add(own);
        }
        _ => unreachable!("{name}"),
    }
}

fn outcomes(trace: &[Step]) -> BTreeSet<State> {
    let mut states = BTreeSet::from([(77, [Vec::new(), Vec::new()])]);
    for stretch in trace.split(|s| matches!(s, Step::Meet)) {
        let mut open: Vec<(State, [usize; 2])> = states.into_iter().map(|s| (s, [0, 0])).collect();
        let (mut seen, mut done) = (BTreeSet::new(), BTreeSet::new());
        while let Some((state, at)) = open.pop() {
            if at == [stretch.len(); 2] {
                done.insert(state);
                continue;
            }
            for half in 0..2 {
                if let Some(&Step::Do(name, site)) = stretch.get(at[half]) {
                    let (mut state, mut at) = (state.clone(), at);
                    run(&mut state, half, name, site);
                    at[half] += 1;
                    if seen.insert((state.clone(), at)) {
                        open.push((state, at));
                    }
                }
            }
        }
        states = done;
    }
    states
}

fn no_worse(words: &[u32]) -> (usize, usize) {
    let (p, st) = built(words);
    let (had, new) = barriers(&p, &st);
    let (before, after) = (meetings(&p, &had), meetings(&p, &new));
    assert!(after <= before);
    if new != had {
        assert!(outcomes(&trace(&p, &new)).is_subset(&outcomes(&trace(&p, &had))));
    }
    (before, after)
}

#[test]
fn removes_commutative_atomic_barriers_inside_loops_safely() {
    let w = looped(&[STORE], &[ADD[0], ADD[1], SUB[0], SUB[1]], &[READ]);
    let (before, after) = no_worse(&w);
    assert!(after < before, "expected fewer meetings: before={before} after={after}");
    let mut tested = 0;
    for a in ALL {
        for b in ALL {
            no_worse(&line(&[a, b]));
            tested += 1;
        }
    }
    assert_eq!(tested, 36);
}
