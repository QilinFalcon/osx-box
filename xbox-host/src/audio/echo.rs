//! The echo of a room: a voice convolved with the room's response, block by block.
//!
//! The game gives the response ready for the hardware: for each block of 1024 samples the
//! spectrum of 2048, those of the block before and its own. The first half of a value is real,
//! the second imaginary, and the highest frequency is left out. So the second half of what comes
//! back from the product of the spectra is that block's part of the sound (overlap-save).
use realfft::num_complex::Complex32;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};
use std::collections::VecDeque;
use std::sync::Arc;

pub const BLOCK: usize = 1024;
const WINDOW: usize = 2 * BLOCK;
/// The first word of a last block that holds the order of the hardware's work and no sound.
const ORDER_OF_WORK: u32 = 0xFFFF_ACE1;
/// Against the plain inverse transform. A guess: how the hardware scales is not known, and
/// with WinMac televisions and telephones in the world were too quiet by ear without it.
const LOUDNESS: f32 = 2.0;

type Spectrum = Box<[Complex32]>;

pub struct Room {
    forth: Arc<dyn RealToComplex<f32>>,
    back: Arc<dyn ComplexToReal<f32>>,
    response: Vec<Spectrum>,
}

/// What one channel has heard: the spectra of its last blocks, the newest first.
pub struct Echo {
    heard: VecDeque<Spectrum>,
    samples: Vec<f32>,
    sum: Vec<Complex32>,
    scratch: Vec<Complex32>,
}

fn spectrum_of(block: &[f32]) -> Spectrum {
    let (values, _) = block.as_chunks::<2>();
    let highest = Complex32::ZERO;
    values.iter().map(|[real, imaginary]| Complex32::new(*real, *imaginary)).chain([highest]).collect()
}

impl Room {
    /// `None` where `response` is not made of whole blocks.
    pub fn new(response: &[f32]) -> Option<Self> {
        let (blocks, []) = response.as_chunks::<WINDOW>() else { return None };
        let blocks = match blocks.split_last() {
            Some((last, others)) if last[0].to_bits() == ORDER_OF_WORK => others,
            _ => blocks,
        };
        let mut planner = RealFftPlanner::new();
        let (forth, back) = (planner.plan_fft_forward(WINDOW), planner.plan_fft_inverse(WINDOW));
        (!blocks.is_empty()).then(|| Self { forth, back, response: blocks.iter().map(|block| spectrum_of(block)).collect() })
    }

    pub fn echo(&self) -> Echo {
        let silence = || vec![Complex32::ZERO; BLOCK + 1].into_boxed_slice();
        Echo {
            heard: std::iter::repeat_with(silence).take(self.response.len()).collect(),
            samples: vec![0.0; WINDOW],
            sum: vec![Complex32::ZERO; BLOCK + 1],
            scratch: vec![Complex32::ZERO; self.forth.get_scratch_len().max(self.back.get_scratch_len())],
        }
    }

    /// The next block of `echo`, for the next block of the voice.
    pub fn sound(&self, echo: &mut Echo, voice: &[f32; BLOCK], out: &mut [f32; BLOCK], gain: f32) {
        let Echo { heard, samples, sum, scratch } = echo;
        samples[..BLOCK].copy_from_slice(voice);
        samples[BLOCK..].fill(0.0);
        heard.rotate_right(1);
        self.forth.process_with_scratch(samples, &mut heard[0], scratch).expect("the lengths are those of the plan");
        sum.fill(Complex32::ZERO);
        for (heard, response) in heard.iter().zip(&self.response) {
            sum.iter_mut().zip(heard.iter().zip(response)).for_each(|(sum, (heard, response))| *sum += heard * response);
        }
        // Of a real sound these two have no imaginary part.
        (sum[0].im, sum[BLOCK].im) = (0.0, 0.0);
        self.back.process_with_scratch(sum, samples, scratch).expect("the lengths are those of the plan");
        let scale = gain * LOUDNESS / WINDOW as f32;
        out.iter_mut().zip(&samples[BLOCK..]).for_each(|(out, sample)| *out = sample * scale);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A response in the hardware's form, from its samples.
    fn for_the_hardware(samples: &[f32]) -> Vec<f32> {
        let forth = RealFftPlanner::new().plan_fft_forward(WINDOW);
        let mut padded = vec![0.0; BLOCK];
        padded.extend(samples);
        padded.resize(padded.len().next_multiple_of(BLOCK) + BLOCK, 0.0);
        let mut words = Vec::new();
        for window in padded.windows(WINDOW).step_by(BLOCK) {
            let mut spectrum = forth.make_output_vec();
            forth.process(&mut window.to_vec(), &mut spectrum).unwrap();
            words.extend(spectrum[..BLOCK].iter().flat_map(|value| [value.re, value.im]));
        }
        words.push(f32::from_bits(ORDER_OF_WORK));
        words.resize(words.len().next_multiple_of(WINDOW), 0.0);
        words
    }

    #[test]
    fn it_is_the_sum_of_the_voice_at_all_the_delays_of_the_room() {
        // Without its highest frequency, which the hardware's form cannot hold.
        let delays = [(0, 0.5), (1, 0.5), (700, 0.25), (701, 0.25), (2100, -0.125), (2101, -0.125)];
        let mut response = vec![0.0; 2500];
        delays.iter().for_each(|(delay, part)| response[*delay] = *part);
        let voice: Vec<f32> = (0..5 * BLOCK).map(|index| (index * 13 % 29) as f32 / 20.0 - 0.7).collect();
        let room = Room::new(&for_the_hardware(&response)).unwrap();
        let mut echo = room.echo();
        let mut heard = Vec::new();
        for block in voice.as_chunks().0 {
            let mut out = [0.0; BLOCK];
            room.sound(&mut echo, block, &mut out, 1.0 / LOUDNESS);
            heard.extend(out);
        }
        for (index, heard) in heard.iter().enumerate() {
            let part = |(delay, part): &(usize, f32)| index.checked_sub(*delay).map_or(0.0, |index| voice[index] * part);
            let expected: f32 = delays.iter().map(part).sum();
            assert!((heard - expected).abs() < 1e-3, "sample {index}: {heard}, not {expected}");
        }
    }

    #[test]
    fn a_response_of_broken_blocks_is_refused() {
        assert!(Room::new(&[0.0; WINDOW + 1]).is_none());
        assert!(Room::new(&[]).is_none());
    }
}
