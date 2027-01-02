//! How far `make` is, said in lines a window can show: `<megabytes done> of <megabytes in all>`, counted
//! in the bytes of the game's own files. A file made before counts as done from the first line on, so
//! whoever reads them knows the pace of this run from the first line.
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

const MEGABYTE: u64 = 1_000_000;
const BETWEEN_LINES: Duration = Duration::from_secs(1);

pub struct Said {
    all: u64,
    /// The files that are done, whole.
    before: u64,
    /// The file that is worked on, and how far it is.
    file: u64,
    within: AtomicU64,
    last_line: Mutex<Instant>,
}

pub fn line(done: u64, all: u64) -> String {
    format!("{} of {}", done.min(all) / MEGABYTE, all / MEGABYTE)
}

impl Said {
    /// `made_before` of `all` bytes need no work.
    pub fn new(all: u64, made_before: u64) -> Self {
        println!("{}", line(made_before, all));
        Self { all, before: made_before, file: 0, within: AtomicU64::new(0), last_line: Mutex::new(Instant::now()) }
    }

    fn done(&self) -> u64 {
        // What is counted within a file is a guess: never past the file's end.
        self.before + self.within.load(Ordering::Relaxed).min(self.file)
    }

    /// The file before is done, and one of `byte_count` begins. At the end: one of none.
    pub fn next_file(&mut self, byte_count: u64) {
        self.before += self.file;
        self.file = byte_count;
        *self.within.get_mut() = 0;
        println!("{}", line(self.done(), self.all));
    }

    /// So many bytes of the file are done. From any thread; a line at most every second.
    pub fn add(&self, byte_count: u64) {
        self.within.fetch_add(byte_count, Ordering::Relaxed);
        let mut last_line = self.last_line.lock().unwrap_or_else(PoisonError::into_inner);
        if last_line.elapsed() >= BETWEEN_LINES {
            *last_line = Instant::now();
            println!("{}", line(self.done(), self.all));
        }
    }

    /// `part` of `whole` of the file is done, in whatever the file is measured in.
    pub fn add_share(&self, part: u64, whole: u64) {
        self.add((u128::from(self.file) * u128::from(part) / u128::from(whole.max(1))) as u64);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_says_megabytes_and_never_more_than_all() {
        assert_eq!(line(12_500_000_000, 209_000_000_000), "12500 of 209000");
        assert_eq!(line(3_000_000, 2_500_000), "2 of 2");
    }

    #[test]
    fn what_is_counted_within_a_file_ends_at_its_end() {
        let mut said = Said::new(1_000, 100);
        said.next_file(300);
        said.add(200);
        assert_eq!(said.done(), 300);
        said.add(200);
        assert_eq!(said.done(), 400, "a guess past the end of the file");
        said.next_file(600);
        said.add_share(1, 3);
        assert_eq!(said.done(), 600);
        said.next_file(0);
        assert_eq!(said.done(), 1_000);
    }
}
