//! Reads the numbers a native header gives its names, for the tests that compare a header
//! with the Rust side.

/// The value `header_text` gives a name: `NAME = 4,` in an enum, `NAME = ONE + ANOTHER,`
/// or `#define NAME 0x4ull`.
pub fn header_value(header_text: &str, name: &str) -> u64 {
    let in_an_enum = format!("{name} = ");
    let defined = format!("#define {name} ");
    let after_name = [in_an_enum, defined]
        .iter()
        .find_map(|introduction| header_text.split(introduction.as_str()).nth(1))
        .unwrap_or_else(|| panic!("{name} is not given a value in the header"));
    let value_text = after_name.split([',', '\n', '/']).next().unwrap_or_default();
    value_text.split('+').map(|term| term_value(header_text, term.trim())).sum()
}

fn term_value(header_text: &str, term: &str) -> u64 {
    if term.starts_with(|first: char| first.is_ascii_alphabetic()) {
        return header_value(header_text, term);
    }
    let digits: String = term.chars().take_while(char::is_ascii_alphanumeric).collect();
    let digits = digits.trim_end_matches("ull");
    let parsed = match digits.strip_prefix("0x") {
        Some(hexadecimal) => u64::from_str_radix(hexadecimal, 16),
        None => digits.parse(),
    };
    parsed.unwrap_or_else(|_| panic!("no number in the header: {term:?}"))
}
