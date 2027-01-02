//! Which console the game plays as, asked at every start. The Series S is what this was tuned for and is
//! faster; the Series X draws more and takes about 3 GB more memory. The choice is the line `console` of the
//! run's `settings.toml`, and the one made last is the first button.
use crate::app::state::Tile;

pub const SERIES_S: Tile = Tile { action: "console-s", label: "Series S" };
pub const SERIES_X: Tile = Tile { action: "console-x", label: "Series X" };

/// Under this much memory the Series X is warned of.
const ENOUGH_FOR_THE_LARGER: u64 = 30 << 30;

fn is_the_line(line: &str) -> bool {
    line.trim_start().strip_prefix("console").is_some_and(|rest| rest.trim_start().starts_with('='))
}

/// Whether the settings say the Series X.
pub fn is_the_larger(settings: &str) -> bool {
    settings.lines().filter(|line| is_the_line(line)).next_back().is_some_and(|line| line.contains("\"x\""))
}

/// The settings with the console chosen, and all their other lines as they were.
pub fn with_the_console(settings: &str, action: &str) -> String {
    let mut lines: Vec<&str> = settings.lines().filter(|line| !is_the_line(line)).collect();
    lines.push(if action == SERIES_X.action { "console = \"x\"" } else { "console = \"s\"" });
    lines.join("\n") + "\n"
}

/// The buttons, the one chosen last first, and what is said above them.
pub fn asked(settings: &str, memory_byte_count: u64) -> (Vec<Tile>, String) {
    let tiles = if is_the_larger(settings) { vec![SERIES_X, SERIES_S] } else { vec![SERIES_S, SERIES_X] };
    let says = if memory_byte_count < ENOUGH_FOR_THE_LARGER {
        "Series S is recommended for this Mac. Series X needs about 3 GB more memory, and the game may close itself."
    } else {
        "Series S is recommended: it runs faster. Series X is sharper and uses about 3 GB more memory."
    };
    (tiles, says.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_series_s_comes_first_until_the_larger_one_was_chosen() {
        assert_eq!(asked("", 32 << 30).0, [SERIES_S, SERIES_X]);
        assert_eq!(asked("people = 1.0\nconsole = \"x\"\n", 32 << 30).0, [SERIES_X, SERIES_S]);
        assert!(asked("", 16 << 30).1.contains("may close itself"));
        assert!(!asked("", 32 << 30).1.contains("may close itself"));
    }

    #[test]
    fn the_choice_is_one_line_and_the_others_stay() {
        let chosen = with_the_console("people = 1.0\n  console = \"s\"\nconsole_order = true\n", SERIES_X.action);
        assert_eq!(chosen, "people = 1.0\nconsole_order = true\nconsole = \"x\"\n");
        assert!(is_the_larger(&chosen));
        assert_eq!(with_the_console(&chosen, SERIES_S.action), "people = 1.0\nconsole_order = true\nconsole = \"s\"\n");
        assert_eq!(with_the_console("", SERIES_S.action), "console = \"s\"\n");
    }
}
