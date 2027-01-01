//! How the game's programs are translated: one set of options for all, and the table
//! `profiles/gta6_programs.txt` of the few that need another.
use super::converter::Target;
use hayt_shader::emit::{self, Options};

const TABLE: &str = include_str!("../../profiles/gta6_programs.txt");

/// The options for all, and those `HOST_TRANSLATOR_TRIALS` names (by commas) on top of them.
fn for_all() -> Options {
    let mut options = for_all_but_the_trials();
    for trial in std::env::var("HOST_TRANSLATOR_TRIALS").unwrap_or_default().split(',') {
        match trial {
            "group_alike" => options.group_alike = true,
            "checks_on_32_bits" => options.checks_on_32_bits = true,
            "one_counter" => options.one_counter = true,
            "folds" => options.folds = true,
            "halves_meet" => options.halves_meet = true,
            "uniform_first" => options.uniform_first = true,
            "lds_order" => options.lds_order = true,
            "keeps_group_memory" => options.halves_whole_wave_no_lds = false,
            "lds_waits" => options.lds_waits = true,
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

pub fn translation_of(container: &[u8], target: Target) -> Translation {
    let hash = blake3::hash(container).to_hex();
    let mut options = for_all();
    for exception in exceptions(TABLE).filter(|exception| hash.starts_with(exception.first_digits)) {
        apply(exception, &mut options);
    }
    // A GPU before Apple9 has no 64-bit atomics on textures: its programs take the locks.
    options.native_atomics &= target.has_wide_atomics();
    // The translator names the programs it has fixes for by this many digits.
    let name = &hash[..16];
    Translation { options, is_mended: emit::water_fixes_for(name) || emit::fog_fix_for(name) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gpu_without_wide_atomics_does_them_under_locks() {
        let native = |gpu_family| translation_of(&[], Target { converter: 1, gpu_family }).options.native_atomics;
        assert_eq!([1007, 1008, 1009, 1010].map(native), [false, false, true, true]);
        assert!(for_all().atomic_locks);
    }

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
