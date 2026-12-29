//! The game's shader database, `SGD5`: its programs, a list for each stage, and the passes that
//! say which of them are drawn with together. The form is known from WinMac (`sgd5.rs`). Numbers
//! are little-endian; a list is its count and its items one behind the other.
use memchr::memmem;

const MAGIC: &[u8] = b"SGD5";
/// Stands before every packed program.
const MARK: u32 = 0x000D_DCE7;
/// In place of a byte count: the bytes stand elsewhere in the file.
const ELSEWHERE: u32 = 0x8000_0000;
const STAGE_COUNT: usize = 6;
const PIXEL: usize = 1;
const COMPUTE: usize = 5;
/// What the engine calls the shader model of a mesh program; they share a list with the vertex programs.
const MESH_KIND: u8 = 0x41;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum NotRead {
    #[error("there is no shader database in the file")]
    None,
    #[error("the shader database at {0:#x} is not understood")]
    At(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Program<'a> {
    packed: &'a [u8],
    byte_count: usize,
    pub is_a_mesh_program: bool,
}

impl Program<'_> {
    pub fn unpacked(&self) -> Option<Vec<u8>> {
        let bytes = miniz_oxide::inflate::decompress_to_vec_with_limit(self.packed, self.byte_count).ok()?;
        (bytes.len() == self.byte_count).then_some(bytes)
    }
}

/// The programs a pass draws with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pass<'a> {
    pub first: Program<'a>,
    pub pixel: Option<Program<'a>>,
    /// The second colour of the pixel program is the second source of the first one's blending.
    pub has_a_second_source: bool,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Database<'a> {
    pub first_stages: Vec<Program<'a>>,
    pub pixel: Vec<Program<'a>>,
    pub compute: Vec<Program<'a>>,
    pub passes: Vec<Pass<'a>>,
}

struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.bytes.split_at_checked(count)?;
        self.bytes = rest;
        Some(taken)
    }

    fn byte(&mut self) -> Option<u8> {
        self.take(1).map(|bytes| bytes[0])
    }

    fn number(&mut self) -> Option<u32> {
        self.take(4)?.try_into().ok().map(u32::from_le_bytes)
    }

    /// The items of a list.
    fn list(&mut self, item_byte_count: usize) -> Option<Vec<&'a [u8]>> {
        let count = self.number()? as usize;
        Some(self.take(count.checked_mul(item_byte_count)?)?.chunks_exact(item_byte_count).collect())
    }

    fn numbers(&mut self) -> Option<Vec<u32>> {
        self.list(4)?.into_iter().map(|item| item.try_into().ok().map(u32::from_le_bytes)).collect()
    }

    fn pass_over_a_block(&mut self) -> Option<()> {
        let byte_count = self.number()? as usize;
        self.take(byte_count).map(drop)
    }

    fn pass_over_a_name(&mut self) -> Option<()> {
        let byte_count = self.byte()?;
        self.take(byte_count.into()).map(drop)
    }

    fn program(&mut self) -> Option<Program<'a>> {
        self.pass_over_a_name()?;
        let is_a_mesh_program = self.byte()? == MESH_KIND;
        let byte_count = self.number()?;
        let mut record = Reader { bytes: self.take(byte_count as usize)? };
        let is_a_program = record.number()? == MARK && record.number()? == byte_count;
        let unpacked_byte_count = record.number()? as usize;
        let (_hash, _what_it_binds) = (self.take(8)?, self.take(0x90)?);
        self.pass_over_a_block()?;
        is_a_program.then_some(Program { packed: record.bytes, byte_count: unpacked_byte_count, is_a_mesh_program })
    }

    /// Adds the passes of one effect to `passes`.
    fn effect(&mut self, programs: &[Vec<Program<'a>>; STAGE_COUNT], passes: &mut Vec<Pass<'a>>) -> Option<()> {
        self.pass_over_a_name()?;
        let _byte_count_once_loaded = self.number()?;
        let mut own = [const { Vec::new() }; STAGE_COUNT];
        for (own, all) in own.iter_mut().zip(programs) {
            *own = self.numbers()?.into_iter().map(|index| all.get(index as usize).copied()).collect::<Option<Vec<_>>>()?;
        }
        self.take(0x50)?;
        let (_rasterizers, _depth_stencils, blendings, _samplers) = (self.list(16)?, self.list(24)?, self.list(68)?, self.list(36)?);
        let (_techniques, of_the_effect, _more) = (self.numbers()?, self.list(24)?, self.numbers()?);
        let strings = self.number()?;
        if strings != ELSEWHERE {
            self.take(strings as usize)?;
        }
        self.pass_over_a_block()?;
        self.pass_over_a_block()?;
        for _ in 0..self.number()? & 0x00FF_FFFF {
            let byte_count = self.number()?;
            self.take(if byte_count == ELSEWHERE { 4 } else { byte_count as usize })?;
        }
        let _names_of_the_techniques = self.pass_over_a_block()?;
        for pass in of_the_effect {
            // The programs count from 1; 0 is none.
            let program = |stage: usize| match usize::from(pass[stage]) {
                0 => Some(None),
                number => own[stage].get(number - 1).copied().map(Some),
            };
            let flags = pass[10];
            let sets_blending = flags & 4 != 0;
            let blending = usize::from(pass[8]) + usize::from(flags >> 7) * 256;
            let has_a_second_source = sets_blending && reads_a_second_source(blendings.get(blending)?);
            let (first, pixel) = (program(0)?, program(PIXEL)?);
            passes.extend(first.map(|first| Pass { first, pixel, has_a_second_source }));
        }
        Some(())
    }

    fn database(&mut self) -> Option<Database<'a>> {
        let (_magic, _version) = (self.take(MAGIC.len())?, self.take(8)?);
        for _shared_block in 0..self.number()? {
            self.pass_over_a_block()?;
        }
        let _strings = self.pass_over_a_block()?;
        let mut programs = [const { Vec::new() }; STAGE_COUNT];
        for of_a_stage in &mut programs {
            *of_a_stage = (0..self.number()?).map(|_| self.program()).collect::<Option<Vec<_>>>()?;
        }
        let mut passes = Vec::new();
        for _ in 0..self.number()? {
            self.effect(&programs, &mut passes)?;
        }
        let [first_stages, pixel, compute] = [0, PIXEL, COMPUTE].map(|stage| std::mem::take(&mut programs[stage]));
        Some(Database { first_stages, pixel, compute, passes })
    }
}

/// `blending` is the engine's short form: 4 bytes, then 8 for each target, of which these are
/// whether it blends, source, target and operation of the colour, the same of the alpha, the mask.
fn reads_a_second_source(blending: &[u8]) -> bool {
    /// `D3D12_BLEND_SRC1_COLOR` to `D3D12_BLEND_INV_SRC1_ALPHA`.
    const OF_THE_SECOND: std::ops::RangeInclusive<u8> = 16..=19;
    let first_target = &blending[4..12];
    first_target[0] != 0 && [1, 2, 4, 5].iter().any(|place| OF_THE_SECOND.contains(&first_target[*place]))
}

/// All databases of a file, as the game's archive holds them.
pub fn databases(file: &[u8]) -> Result<Vec<Database<'_>>, NotRead> {
    let mut found = Vec::new();
    let mut behind = 0;
    while let Some(at) = memmem::find(&file[behind..], MAGIC).map(|at| behind + at) {
        let mut reader = Reader { bytes: &file[at..] };
        found.push(reader.database().ok_or(NotRead::At(at))?);
        behind = file.len() - reader.bytes.len();
    }
    if found.is_empty() { Err(NotRead::None) } else { Ok(found) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(bytes: &[u8]) -> Vec<u8> {
        [&(bytes.len() as u32).to_le_bytes()[..], bytes].concat()
    }

    fn program(kind: u8, text: &[u8]) -> Vec<u8> {
        let packed = miniz_oxide::deflate::compress_to_vec(text, 6);
        let byte_count = packed.len() as u32 + 12;
        let record = [&MARK.to_le_bytes()[..], &byte_count.to_le_bytes(), &(text.len() as u32).to_le_bytes(), &packed].concat();
        [&[2, b'a', 0, kind][..], &block(&record), &[0; 8 + 0x90], &block(b"more")].concat()
    }

    fn list(items: &[&[u8]]) -> Vec<u8> {
        [&(items.len() as u32).to_le_bytes()[..], &items.concat()].concat()
    }

    fn file(second_source: u8) -> Vec<u8> {
        let mut blending = [0; 68];
        blending[4..12].copy_from_slice(&[1, 5, second_source, 1, 2, 1, 1, 15]);
        let mut pass = [0; 24];
        (pass[0], pass[1], pass[10]) = (1, 1, 4);
        let one = 0_u32.to_le_bytes();
        let none = list(&[]);
        let of_the_stages = [list(&[&one]), list(&[&one]), none.clone(), none.clone(), none.clone(), none.clone()].concat();
        let states = [none.clone(), none.clone(), list(&[&blending]), none.clone(), none.clone(), list(&[&pass]), none.clone()].concat();
        let ends = [&ELSEWHERE.to_le_bytes()[..], &block(b""), &block(b"x"), &none, &block(b"names")].concat();
        let effect = [&[2, b'e', 0][..], &[0; 4], &of_the_stages, &[0; 0x50], &states, &ends].concat();
        let programs = [
            list(&[&program(MESH_KIND, b"mesh")]),
            list(&[&program(0x32, b"pixel")]),
            none.clone(),
            none.clone(),
            none,
            list(&[&program(0x32, b"compute")]),
        ];
        [b"an archive SGD5", &[0; 8][..], &list(&[&block(b"shared")]), &block(b"strings"), &programs.concat(), &list(&[&effect]), b"end"]
            .concat()
    }

    #[test]
    fn the_programs_and_the_passes_that_pair_them_are_read() {
        for (factor, is_second) in [(17, true), (6, false)] {
            let file = file(factor);
            let [database] = &databases(&file).unwrap()[..] else { panic!("one database") };
            let [pass] = database.passes[..] else { panic!("one pass") };
            assert_eq!(pass.first.unpacked().as_deref(), Some(&b"mesh"[..]));
            assert_eq!(pass.pixel.unwrap().unpacked().as_deref(), Some(&b"pixel"[..]));
            assert_eq!((pass.first.is_a_mesh_program, pass.has_a_second_source), (true, is_second));
            assert_eq!(database.compute[0].unpacked().as_deref(), Some(&b"compute"[..]));
        }
    }

    #[test]
    fn a_file_that_breaks_off_is_refused() {
        let whole = file(6);
        assert_eq!(databases(&whole[..whole.len() - 12]), Err(NotRead::At(11)));
        assert_eq!(databases(b"nothing"), Err(NotRead::None));
    }
}
