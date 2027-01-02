//! What `launcher/scripts/play.sh` sets with `sudo` before a start, and the app does not: it asks for
//! no password in this version. Here it only looks, and the run's output says what stays as macOS has it.
//!
//! THE PLACE FOR LATER: to offer them, give `NotSet` a screen of its own in `flow::through`, before the
//! game starts, and set what the user agrees to with the system's own password window.
use crate::app::machine::said;

/// What the GPU may keep in memory; macOS' own limit is lower. The same as the guard closes the game at.
const GPU_MEGABYTES: &str = "26624";
/// Apple's telemetry, which once took 85 % of a core for a whole drive.
const TELEMETRY: &str = "com.apple.signpost.signpost_reporter";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotSet {
    pub gpu_memory_limit: bool,
    pub telemetry_off: bool,
}

impl NotSet {
    /// From `sysctl -n iogpu.wired_limit_mb` and `launchctl print-disabled system`.
    pub fn of(gpu_limit: &str, disabled_services: &str) -> Self {
        let is_off = disabled_services.lines().any(|line| line.contains(TELEMETRY) && line.trim_end().ends_with("=> disabled"));
        Self { gpu_memory_limit: gpu_limit.trim() != GPU_MEGABYTES, telemetry_off: !is_off }
    }

    pub fn looked_at() -> Self {
        let gpu_limit = said("/usr/sbin/sysctl", &["-n", "iogpu.wired_limit_mb"]).unwrap_or_default();
        Self::of(&gpu_limit, &said("/bin/launchctl", &["print-disabled", "system"]).unwrap_or_default())
    }

    /// For the run's output: a line for each that is not set.
    pub fn in_words(self) -> String {
        let gpu = if self.gpu_memory_limit { format!("the GPU's memory limit stays macOS' own (play.sh sets iogpu.wired_limit_mb={GPU_MEGABYTES})\n") } else { String::new() };
        let telemetry = if self.telemetry_off { format!("{TELEMETRY} is not disabled (play.sh disables it)\n") } else { String::new() };
        gpu + &telemetry
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DISABLED: &str = "disabled services = {\n\t\"com.apple.signpost.signpost_reporter\" => disabled\n\t\"com.apple.ftpd\" => disabled\n}";

    #[test]
    fn what_the_script_would_set_is_seen_and_said() {
        assert_eq!(NotSet::of("26624\n", DISABLED), NotSet { gpu_memory_limit: false, telemetry_off: false });
        assert_eq!(NotSet::of("26624", DISABLED).in_words(), "");
        let neither = NotSet::of("0", &DISABLED.replace("signpost_reporter\" => disabled", "signpost_reporter\" => enabled"));
        assert_eq!(neither, NotSet { gpu_memory_limit: true, telemetry_off: true });
        assert_eq!(neither.in_words().lines().count(), 2);
        assert!(NotSet::of("", "").telemetry_off);
    }
}
