//! The shader conversion inside Wine, with programs that stand in the game's own file.
use std::path::Path;

#[link(name = "trial_by_number", kind = "raw-dylib")]
unsafe extern "system" {
    fn ConvertAProgram(container: *const u8, byte_count: usize) -> usize;
}

/// How many containers of programs the file has, and how many of them were converted.
pub fn converted(program: &Path) -> std::io::Result<(usize, usize)> {
    const HEADER_BYTE_COUNT: usize = 32;
    let bytes = std::fs::read(program)?;
    let starts = (0..bytes.len().saturating_sub(HEADER_BYTE_COUNT)).filter(|at| bytes[*at..].starts_with(b"DXBC"));
    let containers = starts.filter_map(|at| {
        let byte_count = u32::from_le_bytes(bytes[at + 24..at + 28].try_into().ok()?) as usize;
        let part_count = u32::from_le_bytes(bytes[at + 28..at + 32].try_into().ok()?);
        bytes.get(at..at + byte_count).filter(|_| (1..64).contains(&part_count))
    });
    // SAFETY: the bytes stand during the call.
    let results: Vec<usize> = containers.map(|container| unsafe { ConvertAProgram(container.as_ptr(), container.len()) }).collect();
    Ok((results.len(), results.iter().filter(|byte_count| **byte_count != 0).count()))
}
