//! The builder's calls while the layer makes no ray structures: the game is told the true size
//! of every structure, as it would be with rays, and nothing is built, copied or made live.
//! The game goes by the sizes when it takes memory and decides what there is a structure of.
use super::base::Base;
use super::memory::GameMemory;
use super::refusal::Refusal;
use super::sizes::{shape_asked, sizes_told};
use crate::report::StageReport;
use graphics_layer_metal::ray_structures::{StructureShape, StructureSizes};
use std::collections::HashMap;

/// Sizes remembered at most; then the device is asked again.
const MOST_SIZES_REMEMBERED: usize = 4096;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Counts {
    size_questions: u64,
    told_no_structure: u64,
    build_calls: u64,
    rehydrate_calls: u64,
    copy_calls: u64,
}

pub struct WithoutRays {
    base: Box<dyn Base + Send>,
    memory: Box<dyn GameMemory + Send>,
    sizes: HashMap<StructureShape, StructureSizes>,
    counts: Counts,
}

impl WithoutRays {
    pub fn new(base: Box<dyn Base + Send>, memory: Box<dyn GameMemory + Send>) -> Self {
        Self { base, memory, sizes: HashMap::new(), counts: Counts::default() }
    }

    pub fn sizes_asked(&mut self, inputs_address: u64) -> [u64; 3] {
        self.counts.size_questions += 1;
        let sizes = shape_asked(&*self.memory, inputs_address).and_then(|shape| self.sizes_of(shape));
        self.counts.told_no_structure += u64::from(sizes.is_err());
        sizes.map_or([0; 3], sizes_told)
    }

    fn sizes_of(&mut self, shape: StructureShape) -> Result<StructureSizes, Refusal> {
        if let Some(sizes) = self.sizes.get(&shape) {
            return Ok(*sizes);
        }
        if !shape.is_within_bounds() {
            return Err(Refusal::TooMany);
        }
        let sizes = self.base.sizes_of(&shape).ok_or(Refusal::NoMemory)?;
        if self.sizes.len() >= MOST_SIZES_REMEMBERED {
            self.sizes.clear();
        }
        self.sizes.insert(shape, sizes);
        Ok(sizes)
    }

    pub fn build_called(&mut self) {
        self.counts.build_calls += 1;
    }

    pub fn rehydrate_called(&mut self) {
        self.counts.rehydrate_calls += 1;
    }

    pub fn copy_called(&mut self) {
        self.counts.copy_calls += 1;
    }

    pub fn report(&self) -> StageReport {
        let Counts { size_questions, told_no_structure, build_calls, rehydrate_calls, copy_calls } = self.counts;
        StageReport {
            name: "without ray structures".to_string(),
            counts: vec![
                ("questions for sizes", size_questions),
                ("questions for sizes answered with no structure", told_no_structure),
                ("calls to build, nothing built", build_calls),
                ("calls to rehydrate, nothing built", rehydrate_calls),
                ("calls to copy, nothing copied", copy_calls),
            ],
            first_difference: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rays::builder_formats::written;
    use crate::rays::written_down::*;

    #[test]
    fn the_sizes_told_are_those_told_with_rays_and_calls_are_only_counted() {
        let (mut rays, mut base) = started();
        let scene_with_inputs = || {
            let mut memory = scene();
            memory.put(0x100, written::inputs(1, 0, 2, 0, 0x2000));
            memory.put(0x200, written::inputs(0, 0, 100, 0, 0x9000));
            memory.put(0x300, written::inputs(1, 0, 0, 0, 0x2000));
            memory
        };
        let asked = [0x100, 0x200, 0x300, 0x400];
        let with_rays = asked.map(|at| rays.sizes_asked(&mut base, &scene_with_inputs(), at));

        let mut without = WithoutRays::new(Box::new(base), Box::new(scene_with_inputs()));
        assert_eq!(asked.map(|at| without.sizes_asked(at)), with_rays);
        assert_eq!(without.sizes_asked(0x100), with_rays[0]);
        without.build_called();
        without.rehydrate_called();
        without.copy_called();
        let counts: Vec<u64> = without.report().counts.iter().map(|(_, count)| *count).collect();
        assert_eq!(counts, [5, 2, 1, 1, 1]);
    }
}
