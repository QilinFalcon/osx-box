//! How the game's programs are translated: one set of options for all, and the table
//! `profiles/gta6_programs.txt` of the few that need another.
use hayt_shader::emit::{self, Options};

const TABLE: &str = include_str!("../../profiles/gta6_programs.txt");

fn for_all() -> Options {
    let mut options = for_all_but_the_trials();
    for trial in std::env::var("HOST_TRANSLATOR_TRIALS").unwrap_or_default().split(',') {
        match trial {
            "lds_waits" => options.lds_waits = true,
            "counted_loops" => options.counted_loops = true,
            "no_loop_discard" => options.no_loop_discard = true,
            "meet_together" => options.meet_together = true,
            "first_lane" => options.first_lane = true,
            "typed_fuse" => options.typed_fuse = true,
            "ray_own_lanes" => options.ray_own_lanes = true,
            "no_whole_wave" => options.halves_whole_wave = false,
            "no_group_skip" => options.halves_group_skip = false,
            "no_fast_first" => options.halves_fast_first = false,
            "no_exec_ballot" => options.halves_exec_ballot = false,
            "no_lds_rounds" => options.lds_rounds = false,
            "no_group_alike" => options.group_alike = false,
            "no_uniform_first" => options.uniform_first = false,
            "idle_guards" => options.idle_guards = true,
            "no_halves_meet" => options.halves_meet = false,
            "no_walk" => options.halves_walk = false,
            "keeps_group_memory" => options.halves_whole_wave_no_lds = false,
            _ => {}
        }
    }
    options
}

fn for_all_but_the_trials() -> Options {
    Options {
        host_wave32: true,
        narrow_waves: true,
        halves_local: true,
        halves_shared_lds: true,
        halves_exchange: true,
        halves_walk: true,
        halves_whole_wave: true,
        halves_whole_wave_no_lds: true,
        halves_group_skip: true,
        halves_fast_first: true,
        halves_exec_ballot: true,
        lds_rounds: true,
        atomic_locks: true,
        atomic_lock_rounds: true,
        atomic_lock_helpers: true,
        atomic_lock_keys: true,
        ray_queries: true,
        f16_host: true,
        f16_lean: true,
        native_f16: true,
        fast_math: true,
        fast_flush: true,
        fast_minmax: true,
        fast_legacy_mul: true,
        dxil_fast_math: true,
        wide_loads: true,
        descriptor_as_data: true,
        bias_as_gradients: true,
        early_depth: true,
        air_direct: true,
        // The layer finds memory by its page and shows a root buffer as the piece it lies in: only
        // this check keeps a program from writing past what it was given.
        air_bounds_check: true,
        native_atomics: true,
        quad_swap: true,
        // Fewer group barriers and first-lane reads of what every lane holds: timed on 96 recorded
        // dispatches, the same bytes written (29 Dec 2026).
        group_alike: true,
        halves_meet: true,
        uniform_first: true,
        shader_clean: emit::clean::ALL,
        ..Options::default()
    }
}

/// How one program is translated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Translation {
    pub options: Options,
    /// The translator has fixes for the program's own code (the water, the fog).
    pub is_mended: bool,
}

impl Translation {
    /// Runs `translate` with the program's fixes on.
    pub fn with_its_fixes<Answer>(self, translate: impl FnOnce(Options) -> Answer) -> Answer {
        emit::with_water_fixes(self.is_mended, || translate(self.options))
    }
}

/// One line of the table, for the programs whose hash begins with `first_digits`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Exception<'a> {
    first_digits: &'a str,
    option: &'a str,
    value: Option<u32>,
}

fn exceptions(table: &str) -> impl Iterator<Item = Exception<'_>> {
    table.lines().filter(|line| !line.starts_with('#')).filter_map(|line| {
        let mut words = line.split_whitespace();
        Some(Exception { first_digits: words.next()?, option: words.next()?, value: words.next().and_then(|value| value.parse().ok()) })
    })
}

/// False for an option the table may not name, or one without its value.
fn apply(exception: Exception<'_>, options: &mut Options) -> bool {
    match (exception.option, exception.value) {
        ("uav_size_level0", None) => options.uav_size_level0 = true,
        ("keeps_group_memory", None) => options.halves_whole_wave_no_lds = false,
        ("min_gather_samples", None) => options.min_gather_samples = true,
        ("frame_seconds_at", at @ Some(_)) => options.frame_seconds_at = at,
        _ => return false,
    }
    true
}

pub fn translation_of(container: &[u8]) -> Translation {
    let hash = blake3::hash(container).to_hex();
    let mut options = for_all();
    for exception in exceptions(TABLE).filter(|exception| hash.starts_with(exception.first_digits)) {
        apply(exception, &mut options);
    }
    // The translator names the programs it has fixes for by this many digits.
    let name = &hash[..16];
    Translation { options, is_mended: emit::water_fixes_for(name) || emit::fog_fix_for(name) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_of_the_table_is_understood() {
        let lines = TABLE.lines().filter(|line| !line.is_empty() && !line.starts_with('#')).count();
        assert_eq!(exceptions(TABLE).count(), lines);
        for exception in exceptions(TABLE) {
            assert!(apply(exception, &mut for_all()), "{exception:?}");
            assert!(
                exception.first_digits.len() >= 8 && exception.first_digits.bytes().all(|digit| digit.is_ascii_hexdigit()),
                "{exception:?}"
            );
        }
        assert!(!apply(Exception { first_digits: "", option: "frame_seconds_at", value: None }, &mut for_all()));
    }
}
