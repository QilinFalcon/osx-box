//! The side of `host-converter`: a program in the words of `conversion.m`, and its parts back.
use crate::conversion::{Answer, Converted, Program, read, write};
use std::ffi::{CStr, CString, c_char};
use std::fs::File;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd};

#[repr(C)]
struct VertexElement {
    semantic: *const c_char,
    semantic_index: u32,
    format: u32,
    slot: u32,
    byte_offset: u32,
    instances_a_value: u32,
    is_of_an_instance: u32,
}

/// `struct convert_program`.
#[repr(C)]
struct Words {
    container: *const u8,
    container_byte_count: u64,
    elements: *const VertexElement,
    element_count: u64,
    stage: u32,
    has_a_second_source: u32,
    gpu_family: u32,
    /// Answered: for `take_converted`, once.
    converted: u64,
    library_byte_count: u64,
    fetch_byte_count: u64,
    reflection_byte_count: u64,
    name: [u8; 128],
    /// Why it was not converted.
    message: [u8; 256],
}

/// `struct take_converted`: room for each part, as long as it was said to be.
#[repr(C)]
struct Take {
    converted: u64,
    library: *mut u8,
    fetch: *mut u8,
    reflection: *mut u8,
}

unsafe extern "C" {
    fn convert_program(words: *mut Words) -> i32;
    fn take_converted(words: *mut Take) -> i32;
}

fn text(bytes: &[u8]) -> String {
    CStr::from_bytes_until_nul(bytes).unwrap_or_default().to_string_lossy().into_owned()
}

fn convert(program: &Program<'_>) -> Answer {
    let names: Vec<CString> = program.elements.iter().map(|element| CString::new(element.semantic.as_str()).unwrap_or_default()).collect();
    let elements: Vec<_> = program
        .elements
        .iter()
        .zip(&names)
        .map(|(element, name)| VertexElement {
            semantic: name.as_ptr(),
            semantic_index: element.semantic_index,
            format: element.format,
            slot: element.slot,
            byte_offset: element.byte_offset,
            instances_a_value: element.instances_a_value,
            is_of_an_instance: element.is_of_an_instance.into(),
        })
        .collect();
    let mut words = Words {
        container: program.container.as_ptr(),
        container_byte_count: program.container.len() as u64,
        elements: elements.as_ptr(),
        element_count: elements.len() as u64,
        stage: program.stage,
        has_a_second_source: program.has_a_second_source.into(),
        gpu_family: program.gpu_family,
        converted: 0,
        library_byte_count: 0,
        fetch_byte_count: 0,
        reflection_byte_count: 0,
        name: [0; 128],
        message: [0; 256],
    };
    // SAFETY: the words name memory of ours that stands during the call.
    if unsafe { convert_program(&mut words) } != 0 {
        return Err(text(&words.message));
    }
    let [mut library, mut fetch, mut reflection] =
        [words.library_byte_count, words.fetch_byte_count, words.reflection_byte_count].map(|byte_count| vec![0; byte_count as usize]);
    let mut take =
        Take { converted: words.converted, library: library.as_mut_ptr(), fetch: fetch.as_mut_ptr(), reflection: reflection.as_mut_ptr() };
    // SAFETY: the program just converted, and room for each part as long as it was said to be.
    unsafe { take_converted(&mut take) };
    Ok(Converted { library, fetch, name: text(&words.name), reflection: String::from_utf8_lossy(&reflection).into_owned() })
}

/// The output for the answers alone. What the converter prints goes to the error output.
fn answers() -> io::Result<File> {
    // SAFETY: the process's own descriptors, of which nothing is held yet.
    unsafe {
        let answers = libc::dup(io::stdout().as_raw_fd());
        if answers < 0 || libc::dup2(io::stderr().as_raw_fd(), io::stdout().as_raw_fd()) < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(File::from_raw_fd(answers))
    }
}

pub fn answer_all() -> io::Result<()> {
    let mut answers = answers()?;
    let mut requests = io::stdin().lock();
    loop {
        let request = match read(&mut requests) {
            Err(end) if end.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
            request => request?,
        };
        let answer = postcard::from_bytes(&request).map_err(|why| why.to_string()).and_then(|program| convert(&program));
        write(&mut answers, &postcard::to_stdvec(&answer).map_err(io::Error::other)?)?;
    }
}
