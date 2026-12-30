//! Apple's toolchain over a library the translator made by itself, for the compute programs that
//! were measured faster with it and wrote the same bytes: through the linker alone, which tidies
//! the code, or through the optimizer first. A trial: only where `HOST_TRANSLATOR_TRIALS` names
//! `toolchain_optimizer`.
use std::path::Path;
use std::process::Command;
use std::sync::OnceLock;

const TABLE: &str = include_str!("../../profiles/gta6_toolchain_optimizer.txt");
const TRIAL: &str = "toolchain_optimizer";
const START_OF_THE_TEXT: &[u8] = b"source_filename";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Link,
    Optimize,
}

/// `container_hash` is the first 16 digits of the BLAKE3 of the program's container.
pub fn way_asked_for(container_hash: &str) -> Option<Way> {
    static IS_ON: OnceLock<bool> = OnceLock::new();
    let is_on = || std::env::var("HOST_TRANSLATOR_TRIALS").is_ok_and(|trials| trials.split(',').any(|trial| trial == TRIAL));
    IS_ON.get_or_init(is_on).then(|| way_in_the_table(container_hash)).flatten()
}

fn way_in_the_table(container_hash: &str) -> Option<Way> {
    let mut words = TABLE.lines().map(str::split_whitespace).find_map(|mut words| (words.next() == Some(container_hash)).then_some(words))?;
    match words.next()? {
        "link" => Some(Way::Link),
        "optimize" => Some(Way::Optimize),
        _ => None,
    }
}

/// Nothing where a tool is missing or refuses: the library then stays as the translator made it.
pub fn through(way: Way, library: &[u8]) -> Option<Vec<u8>> {
    let name = format!("host-toolchain-optimizer-{}-{}", std::process::id(), &blake3::hash(library).to_hex()[..16]);
    let folder = std::env::temp_dir().join(name);
    std::fs::create_dir_all(&folder).ok()?;
    let files = ["made.metallib", "made.ll", "made.air", "better.air", "better.metallib"].map(|file| folder.join(file));
    let better = through_the_tools(way, library, &files);
    for file in &files {
        let _ = std::fs::remove_file(file);
    }
    let _ = std::fs::remove_dir(&folder);
    better
}

fn through_the_tools(way: Way, library: &[u8], [made, text, read, better, packed]: &[std::path::PathBuf; 5]) -> Option<Vec<u8>> {
    std::fs::write(made, library).ok()?;
    let said = Command::new("xcrun").args(["metal-objdump", "--disassemble"]).arg(made).output().ok()?;
    let start = said.stdout.windows(START_OF_THE_TEXT.len()).position(|window| window == START_OF_THE_TEXT)?;
    std::fs::write(text, &said.stdout[start..]).ok()?;
    tool("metal-as", &[], text, read)?;
    let linked = match way {
        Way::Link => read,
        Way::Optimize => {
            tool("metal-opt", &["-O2"], read, better)?;
            better
        }
    };
    tool("metallib", &[], linked, packed)?;
    std::fs::read(packed).ok()
}

fn tool(name: &str, options: &[&str], from: &Path, to: &Path) -> Option<()> {
    let ended = Command::new("xcrun").arg(name).args(options).arg(from).arg("-o").arg(to).output().ok()?;
    ended.status.success().then_some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_of_the_table_names_a_program_by_sixteen_digits_and_a_way() {
        let rows: Vec<_> = TABLE.lines().filter(|line| !line.starts_with('#') && !line.is_empty()).collect();
        assert!(!rows.is_empty());
        for row in rows {
            let digits = row.split_whitespace().next().unwrap();
            assert!(digits.len() == 16 && digits.bytes().all(|digit| digit.is_ascii_hexdigit()), "{row}");
            assert!(way_in_the_table(digits).is_some(), "{row}");
        }
        assert_eq!(way_in_the_table("0000000000000000"), None);
    }

    #[test]
    fn what_is_no_library_stays_as_it_is() {
        assert_eq!(through(Way::Link, b"not a library"), None);
        assert_eq!(through(Way::Optimize, b"not a library"), None);
    }
}
