//! What is said between the host and a process that has Apple's shader converter, and how:
//! the number of bytes, then the bytes.
use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};

/// One element of a vertex layout, in the numbers of Microsoft's public `d3d12.h`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Element {
    pub semantic: String,
    pub semantic_index: u32,
    pub format: u32,
    pub slot: u32,
    pub byte_offset: u32,
    pub instances_a_value: u32,
    pub is_of_an_instance: bool,
}

/// A program of Microsoft's intermediate language.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Program<'a> {
    pub container: &'a [u8],
    /// 0: by itself; 1 and 2: the vertex and the geometry program of an emulated geometry stage.
    pub stage: u32,
    pub has_a_second_source: bool,
    pub gpu_family: u32,
    pub elements: Vec<Element>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Converted {
    pub library: Vec<u8>,
    pub name: String,
    /// The library with the function that fetches a vertex; empty where nothing was asked.
    pub fetch: Vec<u8>,
    /// What the converter says of the program, in JSON.
    pub reflection: String,
}

/// The converted program, or why there is none.
pub type Answer = Result<Converted, String>;

pub fn write(to: &mut impl Write, message: &[u8]) -> io::Result<()> {
    let count = u32::try_from(message.len()).map_err(io::Error::other)?;
    to.write_all(&count.to_le_bytes())?;
    to.write_all(message)?;
    to.flush()
}

pub fn read(from: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut count = [0; 4];
    from.read_exact(&mut count)?;
    let mut message = vec![0; u32::from_le_bytes(count) as usize];
    from.read_exact(&mut message)?;
    Ok(message)
}
