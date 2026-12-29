//! The buffers made over runs of the game's addresses that no one buffer of a commit or a
//! section holds whole: each by the addresses it is over. Runs may overlap each other.
use crate::pass::host::BytesOfTheGame;
use graphics_layer_metal::list::BufferHandle;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OverARun {
    pub bytes: BytesOfTheGame,
    pub buffer: BufferHandle,
}

fn end_of(bytes: BytesOfTheGame) -> u64 {
    bytes.address.saturating_add(bytes.byte_count)
}

#[derive(Default)]
pub struct Runs(Vec<OverARun>);

impl Runs {
    /// A run that is over all of `bytes`.
    pub fn over(&self, bytes: BytesOfTheGame) -> Option<OverARun> {
        self.0
            .iter()
            .find(|run| run.bytes.address <= bytes.address && end_of(bytes) <= end_of(run.bytes))
            .copied()
    }

    pub fn stand(&mut self, run: OverARun) {
        self.0.push(run);
    }

    /// Every run over a byte of `bytes`, taken out.
    pub fn take_out_meeting(&mut self, bytes: BytesOfTheGame) -> Vec<OverARun> {
        let meets = |run: &OverARun| run.bytes.address < end_of(bytes) && bytes.address < end_of(run.bytes);
        let taken = self.0.iter().copied().filter(meets).collect();
        self.0.retain(|run| !meets(run));
        taken
    }

    pub fn all(&self) -> impl Iterator<Item = BytesOfTheGame> + '_ {
        self.0.iter().map(|run| run.bytes)
    }

    pub fn count(&self) -> usize {
        self.0.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn run(address: u64, byte_count: u64, buffer: u64) -> OverARun {
        OverARun {
            bytes: BytesOfTheGame { address, byte_count },
            buffer: BufferHandle(buffer),
        }
    }

    const fn bytes(address: u64, byte_count: u64) -> BytesOfTheGame {
        BytesOfTheGame { address, byte_count }
    }

    #[test]
    fn a_run_is_over_bytes_only_if_it_is_over_all_of_them() {
        let mut runs = Runs::default();
        runs.stand(run(0x1000, 0x2000, 1));
        assert_eq!(runs.over(bytes(0x1000, 0x2000)), Some(run(0x1000, 0x2000, 1)));
        assert_eq!(runs.over(bytes(0x2ff0, 0x10)), Some(run(0x1000, 0x2000, 1)));
        assert_eq!(runs.over(bytes(0x2ff0, 0x11)), None);
        assert_eq!(runs.over(bytes(0xfff, 2)), None);
    }

    #[test]
    fn every_run_over_a_byte_that_goes_is_taken_out_and_no_other() {
        let mut runs = Runs::default();
        runs.stand(run(0x1000, 0x2000, 1));
        runs.stand(run(0x2000, 0x2000, 2));
        runs.stand(run(0x4000, 0x1000, 3));
        assert_eq!(
            runs.take_out_meeting(bytes(0x2fff, 1)),
            [run(0x1000, 0x2000, 1), run(0x2000, 0x2000, 2)]
        );
        assert_eq!(runs.take_out_meeting(bytes(0x3000, 0x1000)), []);
        assert_eq!(runs.count(), 1);
    }
}
