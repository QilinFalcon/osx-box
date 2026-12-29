//! What every bringing cost, step by step: a line for each in the file `GRAPHICS_LAYER_TEXTURE_TRACE`
//! names, or nothing where it names none. The times are microseconds of the system's clock,
//! so that lines others write of the same texture (who read its bytes, who watches the game's
//! slots) can be held against these.
use super::*;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::time::SystemTime;

const HEAD: &str = "texture,number,width,height,metal format,first level,levels end,memory,bytes,written,taken,planned,untiling,untiled,committed,shown\n";

/// The steps of one bringing, in their order.
#[derive(Clone, Debug)]
pub(super) struct Brought {
    pub(super) games_texture: usize,
    pub(super) number: u64,
    pub(super) description: StreamedTextureDescription,
    pub(super) levels: Range<u32>,
    pub(super) memory_address: usize,
    pub(super) byte_count: usize,
    /// The game wrote the view.
    pub(super) written: Instant,
    /// The bringing thread took the note.
    pub(super) taken: Instant,
    /// Tiles and staging stand.
    pub(super) planned: Instant,
    /// Its rows were read out of the game's memory from here to there.
    pub(super) untiled: [Instant; 2],
    /// The list with its levels was committed.
    pub(super) committed: Instant,
}

/// An instant and the system's time at it: what turns the one into the other.
struct Clock {
    instant: Instant,
    microseconds: u64,
}

impl Clock {
    fn started() -> Self {
        let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
        Self {
            instant: Instant::now(),
            microseconds: since.as_micros() as u64,
        }
    }

    fn at(&self, instant: Instant) -> u64 {
        let before = self.instant.saturating_duration_since(instant).as_micros() as u64;
        self.microseconds + instant.saturating_duration_since(self.instant).as_micros() as u64 - before
    }
}

pub(super) struct Trace {
    clock: Clock,
    file: BufWriter<File>,
}

impl Trace {
    pub(super) fn asked_for() -> Option<Self> {
        let path = std::env::var_os("GRAPHICS_LAYER_TEXTURE_TRACE")?;
        let mut file = BufWriter::with_capacity(1 << 16, File::create(path).ok()?);
        file.write_all(HEAD.as_bytes()).ok()?;
        Some(Self {
            clock: Clock::started(),
            file,
        })
    }

    /// Programs find the levels from `shown` on. A line that cannot be written is lost.
    pub(super) fn shown(&mut self, brought: &Brought, shown: Instant) {
        let of = &brought.description;
        let [untiling, untiled] = brought.untiled;
        let _ = write!(
            self.file,
            "{:#x},{},{},{},{},{},{},{:#x},{}",
            brought.games_texture,
            brought.number,
            of.width,
            of.height,
            of.pixel_format_metal_number,
            brought.levels.start,
            brought.levels.end,
            brought.memory_address,
            brought.byte_count
        );
        for at in [brought.written, brought.taken, brought.planned, untiling, untiled, brought.committed, shown] {
            let _ = write!(self.file, ",{}", self.clock.at(at));
        }
        let _ = self.file.write_all(b"\n");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_before_and_after_the_start_keep_their_distance() {
        let clock = Clock::started();
        let later = clock.instant + Duration::from_millis(5);
        assert_eq!(clock.at(later) - clock.at(clock.instant), 5000);
        if let Some(earlier) = clock.instant.checked_sub(Duration::from_millis(3)) {
            assert_eq!(clock.at(clock.instant) - clock.at(earlier), 3000);
        }
    }
}
