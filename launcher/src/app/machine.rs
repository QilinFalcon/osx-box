//! Whether this Mac can run the game, in plain words: the chip, macOS, the memory, and Apple's
//! shader converter, which the app may or may not carry itself.
use crate::app::state::{Mark, Row};
use std::path::Path;
use std::process::Command;

const LEAST_MACOS: u32 = 27;
/// The only size that was tried.
const TRIED_MEMORY_GB: u64 = 32;

/// What to do about a converter that is not there.
const INSTALL_THE_CONVERTER: &str = "The game needs Apple\u{2019}s free Metal Shader Converter. Download it from \
developer.apple.com/metal/shader-converter, open the installer, then come back here.";

pub fn chip(is_apple_silicon: bool) -> Row {
    let (mark, says) = match is_apple_silicon {
        true => (Mark::Ok, "This Mac has one."),
        false => (Mark::Missing, "This Mac has an Intel chip. Only a Mac with Apple silicon can run this."),
    };
    Row { name: "Apple silicon", mark, says: says.into() }
}

/// `version` as `sw_vers -productVersion` says it.
pub fn system(version: &str) -> Row {
    let major = version.split('.').next().and_then(|major| major.parse::<u32>().ok());
    let (mark, says) = match major {
        Some(major) if major >= LEAST_MACOS => (Mark::Ok, format!("This Mac has macOS {version}.")),
        Some(_) => (Mark::Missing, format!("This Mac has macOS {version}. Update macOS in System Settings.")),
        None => (Mark::Missing, "The version of macOS could not be read.".into()),
    };
    Row { name: "macOS 27 or newer", mark, says }
}

pub fn memory(byte_count: u64) -> Row {
    let gigabytes = byte_count >> 30;
    let (mark, says) = match gigabytes >= TRIED_MEMORY_GB {
        true => (Mark::Ok, format!("{gigabytes} GB.")),
        false => (
            Mark::Warning,
            format!("{gigabytes} GB. This has only been tried with {TRIED_MEMORY_GB} GB: with less the game may close itself. You can go on."),
        ),
    };
    Row { name: "Memory", mark, says }
}

pub fn shader_converter(found: Option<&Path>) -> Row {
    let (mark, says) = match found {
        Some(_) => (Mark::Ok, "Found."),
        None => (Mark::Missing, INSTALL_THE_CONVERTER),
    };
    Row { name: "Apple's shader converter", mark, says: says.into() }
}

/// What a program of the system says, without the end of its line.
pub fn said(program: &str, words: &[&str]) -> Option<String> {
    let said = Command::new(program).args(words).output().ok()?;
    Some(String::from_utf8(said.stdout).ok()?.trim_end().to_owned())
}

pub fn memory_byte_count() -> u64 {
    said("/usr/sbin/sysctl", &["-n", "hw.memsize"]).and_then(|count| count.parse().ok()).unwrap_or(0)
}

/// The rows of the check, as this Mac stands.
pub fn looked_at(converter: Option<&Path>) -> Vec<Row> {
    let is_apple_silicon = said("/usr/sbin/sysctl", &["-n", "hw.optional.arm64"]).as_deref() == Some("1");
    let version = said("/usr/bin/sw_vers", &["-productVersion"]).unwrap_or_default();
    vec![chip(is_apple_silicon), system(&version), memory(memory_byte_count()), shader_converter(converter)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macos_27_and_newer_will_do() {
        assert_eq!(system("27.3").mark, Mark::Ok);
        assert_eq!(system("28.0.1").says, "This Mac has macOS 28.0.1.");
        assert_eq!(system("26.4").says, "This Mac has macOS 26.4. Update macOS in System Settings.");
        assert_eq!(system("").mark, Mark::Missing);
    }

    #[test]
    fn less_memory_than_was_tried_is_a_warning_and_no_refusal() {
        assert_eq!(memory(32 << 30), Row { name: "Memory", mark: Mark::Ok, says: "32 GB.".into() });
        assert_eq!(memory(64 << 30).mark, Mark::Ok);
        let less = memory(16 << 30);
        assert_eq!(less.mark, Mark::Warning);
        assert_eq!(less.says, "16 GB. This has only been tried with 32 GB: with less the game may close itself. You can go on.");
    }

    #[test]
    fn the_chip_and_the_converter_are_there_or_missing() {
        assert_eq!(chip(true).mark, Mark::Ok);
        assert_eq!(chip(false).mark, Mark::Missing);
        assert_eq!(shader_converter(Some(Path::new("/usr/local/lib/libmetalirconverter.dylib"))).mark, Mark::Ok);
        assert_eq!(shader_converter(None).says, INSTALL_THE_CONVERTER);
    }
}
