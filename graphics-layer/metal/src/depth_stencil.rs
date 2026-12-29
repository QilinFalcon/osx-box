//! The words a depth-stencil state of Metal is made from. Whoever has the device makes one
//! of them with the layer's own native code (`native/metal4_depth_stencil.m`) and gives a
//! handle, which a fixed state of a pass list names.
use crate::render_pass::{DepthStencilDescription, StencilFace};

/// A face of the stencil test: whether there is one, then its six words.
const FACE_WORD_COUNT: usize = 7;
/// The depth compare, the depth write, the front face, the back face.
pub const DEPTH_STENCIL_WORD_COUNT: usize = 2 + 2 * FACE_WORD_COUNT;

fn face_words(face: Option<&StencilFace>) -> [u64; FACE_WORD_COUNT] {
    face.map_or([0; FACE_WORD_COUNT], |face| {
        [
            1,
            face.when_the_stencil_test_fails as u64,
            face.when_the_depth_test_fails as u64,
            face.when_both_pass as u64,
            face.compare as u64,
            u64::from(face.read_mask),
            u64::from(face.write_mask),
        ]
    })
}

impl DepthStencilDescription {
    pub fn words(&self) -> [u64; DEPTH_STENCIL_WORD_COUNT] {
        let mut words = [0; DEPTH_STENCIL_WORD_COUNT];
        words[..2].copy_from_slice(&[self.depth_compare as u64, u64::from(self.depth_write)]);
        words[2..2 + FACE_WORD_COUNT].copy_from_slice(&face_words(self.front.as_ref()));
        words[2 + FACE_WORD_COUNT..].copy_from_slice(&face_words(self.back.as_ref()));
        words
    }
}

/// Why there is no state, as the native code says it (`SeamsDepthStencilStatus`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DepthStencilStatus {
    WordsDescribeNone = 1,
    RefusedByTheDevice = 2,
    /// Whoever has the device gave no answer, or a word this side does not know.
    NotAnswered,
}

impl DepthStencilStatus {
    pub fn of_word(word: u64) -> Self {
        match word {
            1 => Self::WordsDescribeNone,
            2 => Self::RefusedByTheDevice,
            _ => Self::NotAnswered,
        }
    }
}
