//! Runs of code pointers in read-only data: where method tables live.
use super::{Image, POINTER_BYTE_COUNT, Rva};

/// An unbroken sequence of pointers into code, stored in read-only data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PointerRun {
    /// Where the first pointer is stored.
    pub start: Rva,
    /// What each pointer points to.
    pub targets: Vec<Rva>,
}

impl PointerRun {
    /// Where the pointer with this index is stored.
    pub fn entry_rva(&self, index: usize) -> Rva {
        self.start + (index * POINTER_BYTE_COUNT) as Rva
    }
}

impl Image<'_> {
    /// Every run of at least `least_pointer_count` code pointers in read-only data.
    pub fn code_pointer_runs(&self, least_pointer_count: usize) -> Vec<PointerRun> {
        let mut runs = Vec::new();
        for section in self.sections().iter().filter(|section| !section.executable && !section.writable) {
            let mut current: Option<PointerRun> = None;
            for (index, stored) in section.bytes.as_chunks::<POINTER_BYTE_COUNT>().0.iter().enumerate() {
                let value = u64::from_le_bytes(*stored);
                let target = self.rva_of_pointer_value(value).filter(|target| self.is_code(*target));
                match (target, current.as_mut()) {
                    (Some(target), Some(run)) => run.targets.push(target),
                    (Some(target), None) => {
                        let start = section.start + (index * POINTER_BYTE_COUNT) as Rva;
                        current = Some(PointerRun {
                            start,
                            targets: vec![target],
                        });
                    }
                    (None, _) => runs.extend(current.take().filter(|run| run.targets.len() >= least_pointer_count)),
                }
            }
            runs.extend(current.take().filter(|run| run.targets.len() >= least_pointer_count));
        }
        runs
    }
}

#[cfg(test)]
mod tests {
    use crate::image::test_image::{PREFERRED_BASE, TestImageBuilder};
    use crate::image::{Image, Layout};

    #[test]
    fn runs_end_at_anything_that_is_not_a_code_pointer() {
        let builder = TestImageBuilder::new().code(&[0xc3; 64]);
        let code = PREFERRED_BASE + u64::from(builder.code_start());
        let words = [code, code + 8, 0, code + 16, code + 24, code + 32, 7];
        let data: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        let built = builder.read_only_data(&data).build();
        let image = Image::parse(&built.file_bytes, Layout::File, None).unwrap();

        let runs = image.code_pointer_runs(2);
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0].start, built.read_only_data_start);
        assert_eq!(runs[0].targets, [built.code_start, built.code_start + 8]);
        assert_eq!(runs[1].start, built.read_only_data_start + 24);
        assert_eq!(runs[1].entry_rva(2), built.read_only_data_start + 40);
        assert_eq!(image.code_pointer_runs(3).len(), 1);
    }
}
