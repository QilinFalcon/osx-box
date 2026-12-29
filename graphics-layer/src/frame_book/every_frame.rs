//! A row for every frame shown, in a file beside the book (`<book>.frames`): how long after
//! the frame before it came, how long the GPU was busy since then, the longest commit that
//! ended in it, and what the layer committed. Kept for the whole run, since a frame that came
//! late is seen only afterwards. The rows are written some at a time.
//!
//! The GPU is some frames behind: a row's GPU times are those of the commits that ended
//! while the frame was made, not of the frame's own. The four columns `idle` say how long the
//! GPU stood still, by what it waited for (`WhatTheGpuDid::idle`). The last six say what was
//! recorded of ray structures since the frame before: built, refitted and copied, each with
//! its triangles.
use super::Sums;
use crate::rays::builder::RayCounts;
use graphics_layer_metal::native_library::WhatTheGpuDid;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

const HEAD: &str = "frame,at ms,gap ms,gpu ms,longest commit ms,commits,passes,compute,draws,barriers,way of the trial,idle nothing handed in ms,idle not begun ms,idle encoded ms,idle not started ms,bottom levels built,triangles built,bottom levels refitted,triangles refitted,copies of ray structures,triangles copied\n";
/// A choice: about two seconds of play, so that a run that is ended loses no more.
const ROWS_WRITTEN_TOGETHER: usize = 32;

static BUSY_MICROSECONDS: AtomicU64 = AtomicU64::new(0);
static IDLE_MICROSECONDS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
static RAY_STRUCTURES: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];
static LONGEST_MICROSECONDS: AtomicU64 = AtomicU64::new(0);
static COMMITS: AtomicU64 = AtomicU64::new(0);

/// After a commit: what the GPU did in the run so far.
pub fn a_commit_was_made(did: &WhatTheGpuDid) {
    COMMITS.fetch_add(1, Ordering::Relaxed);
    BUSY_MICROSECONDS.fetch_max(did.busy.as_micros() as u64, Ordering::Relaxed);
    for (kept, idle) in IDLE_MICROSECONDS.iter().zip(did.idle) {
        kept.fetch_max(idle.as_micros() as u64, Ordering::Relaxed);
    }
    if let Some((_, longest)) = did.slowest_since_asked {
        LONGEST_MICROSECONDS.fetch_max(longest.as_micros() as u64, Ordering::Relaxed);
    }
}

/// After a call of the ray structures' builder: what was recorded in the run so far.
pub fn ray_structures_so_far(counts: &RayCounts) {
    let so_far = [
        counts.bottom_levels_built,
        counts.triangles_built,
        counts.bottom_levels_refitted,
        counts.triangles_refitted,
        counts.copies,
        counts.triangles_copied,
    ];
    for (kept, count) in RAY_STRUCTURES.iter().zip(so_far) {
        kept.store(count, Ordering::Relaxed);
    }
}

#[derive(Debug, Default)]
pub(super) struct EveryFrame {
    began: Option<Instant>,
    shown_last: Duration,
    busy_then: u64,
    idle_then: [u64; 4],
    ray_structures_then: [u64; 6],
    rows: String,
    row_count: usize,
}

impl EveryFrame {
    /// The frame `frame` was shown now with the work `sums`. The rows to write, once there
    /// are enough of them.
    pub(super) fn shown(&mut self, frame: u64, sums: &Sums, now: Instant) -> Option<String> {
        let at = now.duration_since(*self.began.get_or_insert(now));
        let gap = at.saturating_sub(self.shown_last);
        self.shown_last = at;
        let busy = BUSY_MICROSECONDS.load(Ordering::Relaxed);
        let busy_since = busy.saturating_sub(std::mem::replace(&mut self.busy_then, busy));
        let idle = IDLE_MICROSECONDS.each_ref().map(|kept| kept.load(Ordering::Relaxed));
        let idle_then = std::mem::replace(&mut self.idle_then, idle);
        let _ = write!(
            self.rows,
            "{frame},{:.1},{:.2},{:.2},{:.2},{},{},{},{},{},{}",
            at.as_secs_f64() * 1e3,
            gap.as_secs_f64() * 1e3,
            busy_since as f64 / 1e3,
            LONGEST_MICROSECONDS.swap(0, Ordering::Relaxed) as f64 / 1e3,
            COMMITS.swap(0, Ordering::Relaxed),
            sums.render_passes,
            sums.compute_pieces,
            sums.counts.draws,
            sums.counts.barriers,
            super::trial::way(),
        );
        for (idle, then) in idle.iter().zip(idle_then) {
            let _ = write!(self.rows, ",{:.2}", idle.saturating_sub(then) as f64 / 1e3);
        }
        let ray_structures = RAY_STRUCTURES.each_ref().map(|kept| kept.load(Ordering::Relaxed));
        let then = std::mem::replace(&mut self.ray_structures_then, ray_structures);
        for (count, then) in ray_structures.iter().zip(then) {
            let _ = write!(self.rows, ",{}", count.saturating_sub(then));
        }
        self.rows.push('\n');
        self.row_count += 1;
        if self.row_count < ROWS_WRITTEN_TOGETHER {
            return None;
        }
        self.row_count = 0;
        Some(std::mem::take(&mut self.rows))
    }
}

/// Behind what the file holds; a row that cannot be written is lost.
pub(super) fn write(book: &Path, rows: &str) {
    let file = super::pictures::beside(book, "frames");
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(file) {
        let is_new = file.metadata().is_ok_and(|file| file.len() == 0);
        let head = if is_new { HEAD } else { "" };
        let _ = file.write_all(format!("{head}{rows}").as_bytes());
    }
}
