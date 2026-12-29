//! Per-program bounds guard for scalar buffer reads that expect zero past the
//! view end.
//!
//! When device-side bounds checks are disabled on Apple GPUs, reading past a
//! raw buffer view's length returns adjacent memory instead of zero. Selected
//! separable Gaussian blur passes compute up to 97 `(offset, weight)` taps
//! regardless of buffer size and depend on out-of-range weights reading as 0.
//!
//! When enabled via [`with_view_ends`] (`HAYT_MAKEUP_FIX=1`), scalar loads on
//! heap/table raw-buffer views with dynamic offsets query `getDimensions` and
//! select 0 for any dword at or past the view's byte length.

use std::cell::Cell;

/// Program hashes (first 16 lowercase hex digits of container BLAKE3).
const PROGRAMS: [&str; 2] = ["fd67a8f1ed9dbd52", "99c77b686a2d332c"];

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
}

/// Runs `f` with scalar view-end bounds checks enabled or disabled for this
/// thread, restoring the previous setting on return or unwind.
pub fn with_view_ends<R>(on: bool, f: impl FnOnce() -> R) -> R {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            ON.set(self.0);
        }
    }
    let _restore = Restore(ON.replace(on));
    f()
}

/// Whether the container BLAKE3 prefix `hash` (16 hex digits) uses view-end
/// clamping and therefore needs a distinct shader cache key.
pub fn view_ends_for(hash: &str) -> bool {
    PROGRAMS.contains(&hash)
}

pub(super) fn on() -> bool {
    ON.get()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_expected_programs_and_restores_thread_local() {
        assert!(view_ends_for("fd67a8f1ed9dbd52"));
        assert!(view_ends_for("99c77b686a2d332c"));
        assert!(!view_ends_for("fd67a8f1ed9dbd53"));
        assert!(!on());
        with_view_ends(true, || {
            assert!(on());
            with_view_ends(false, || assert!(!on()));
            assert!(on());
        });
        assert!(!on());
    }
}
