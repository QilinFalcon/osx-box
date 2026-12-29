// SPDX-License-Identifier: LGPL-2.1-or-later

//! The frame decoder of XMA2, a port of FFmpeg's (`libavcodec/wmaprodec.c`) by the authors of
//! github.com/HaydnTrigg/xma-rs, taken at commit 8916faa. Their files are as they were but
//! for the end of `wmapro.rs` and the tests of `imdct`; this file is ours. Theirs takes a
//! whole stream at once; the console's hardware begins anywhere, loops, and stops when its
//! buffer is full, so this one takes a frame at a time.
//!
//! This library is under the GNU LGPL, version 2.1 or later (`LICENSE`).
mod bits;
#[allow(dead_code)]
mod imdct;
mod tables;
mod vlc;
#[allow(dead_code)]
mod wmapro;

use imdct::Kernel;
use wmapro::{StreamFrame, WmaPro};

pub const FRAME_SAMPLE_COUNT: usize = wmapro::SAMPLES_PER_FRAME;
/// More bytes than any frame has: its length is a number of 15 bits.
pub const MOST_FRAME_BYTES: usize = 4096;

/// What a frame leaves for the next one, which begins on top of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Overlap {
    samples: Vec<[f32; FRAME_SAMPLE_COUNT / 2]>,
    lengths: Vec<usize>,
}

pub struct Frames {
    decoder: WmaPro,
    frame: StreamFrame,
}

impl Frames {
    /// Nothing for other than one or two channels.
    pub fn new(channel_count: usize, sample_rate: u32) -> Option<Self> {
        let decoder = WmaPro::new(Kernel::detect(), channel_count, i32::try_from(sample_rate).ok()?).ok()?;
        Some(Self { decoder, frame: StreamFrame::new() })
    }

    /// The samples of each channel, in [-1, 1], from the `bit_count` bits of one frame, which
    /// begin with the first bit of `bytes`.
    pub fn decode(&mut self, bytes: &[u8], bit_count: usize) -> Result<&[Vec<f32>], String> {
        self.decoder.decode_one(bytes, bit_count, &mut self.frame)?;
        Ok(&self.frame.samples[..self.decoder.channel_count()])
    }

    pub fn overlap(&self) -> Overlap {
        let (samples, lengths) = self.decoder.overlaps().map(|(samples, length)| (*samples, length)).unzip();
        Overlap { samples, lengths }
    }

    /// Goes on from what another stream has left. Nothing happens where that one had another
    /// number of channels.
    pub fn go_on_from(&mut self, overlap: &Overlap) {
        if overlap.lengths.len() == self.decoder.channel_count() {
            self.decoder.set_overlaps(overlap.samples.iter().zip(overlap.lengths.iter().copied()));
        }
    }
}
