//! One upscale by Metal's temporal scaler for Metal 4 (`MTL4FXTemporalScaler`): a list of its
//! own that holds one command, because the scaler takes a command buffer and no encoder. It is
//! encoded with no encoder open, between two queue barriers of the back end's own
//! (`native/metal4_upscale.h`).
//!
//! The scaler is kept by the native side from one upscale to the next, with its history. It is
//! made anew, and so starts without history, when the formats or sizes of an upscale differ
//! from the one before.
use crate::render_pass::TextureHandle;
use std::sync::atomic::{AtomicU64, Ordering};

pub const UPSCALE_WORD_COUNT: usize = 11;

mod word {
    pub const COLOUR: usize = 0;
    pub const DEPTH: usize = 1;
    pub const MOTION: usize = 2;
    pub const OUTPUT: usize = 3;
    pub const INPUT_SIZE: usize = 4;
    pub const OUTPUT_SIZE: usize = 5;
    pub const JITTER: usize = 6;
    pub const MOTION_SCALE: usize = 7;
    pub const FLAGS: usize = 8;
    pub const CAMERA_PLANES: usize = 9;
    pub const ANGLE_AND_FRAME_TIME: usize = 10;
}

mod flag {
    pub const HISTORY_IS_DROPPED: u64 = 1 << 0;
    pub const DEPTH_IS_REVERSED: u64 = 1 << 1;
    pub const EXPOSURE_IS_FOUND_BY_THE_SCALER: u64 = 1 << 2;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Upscale {
    pub colour: TextureHandle,
    pub depth: TextureHandle,
    /// Texels of motion in a frame, at the size of the input.
    pub motion: TextureHandle,
    pub output: TextureHandle,
    pub input_size: [u32; 2],
    pub output_size: [u32; 2],
    pub jitter: [f32; 2],
    pub motion_scale: [f32; 2],
    pub depth_is_reversed: bool,
    /// The scaler finds the exposure in the picture. Not so, and it is given an exposure of
    /// one. A scaler is made for one of the two.
    pub exposure_is_found_by_the_scaler: bool,
    pub history_is_dropped: bool,
    /// For a frame in between made of this upscale's depth and motion
    /// (`native/metal4_frames_between.h`).
    pub view: ViewOfAFrame,
}

/// What the game says of the camera and the frame its upscale is of. The scaler takes none of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewOfAFrame {
    pub near_plane: f32,
    pub far_plane: f32,
    /// The camera's vertical angle of view, in radians.
    pub vertical_angle: f32,
    pub seconds_since_the_frame_before: f32,
}

fn pair(low: u32, high: u32) -> u64 {
    u64::from(low) | u64::from(high) << 32
}

impl Upscale {
    pub fn words(&self) -> [u64; UPSCALE_WORD_COUNT] {
        let mut words = [0; UPSCALE_WORD_COUNT];
        words[word::COLOUR] = self.colour.0;
        words[word::DEPTH] = self.depth.0;
        words[word::MOTION] = self.motion.0;
        words[word::OUTPUT] = self.output.0;
        words[word::INPUT_SIZE] = pair(self.input_size[0], self.input_size[1]);
        words[word::OUTPUT_SIZE] = pair(self.output_size[0], self.output_size[1]);
        words[word::JITTER] = pair(self.jitter[0].to_bits(), self.jitter[1].to_bits());
        words[word::MOTION_SCALE] = pair(self.motion_scale[0].to_bits(), self.motion_scale[1].to_bits());
        let mut flags = 0;
        if self.history_is_dropped {
            flags |= flag::HISTORY_IS_DROPPED;
        }
        if self.depth_is_reversed {
            flags |= flag::DEPTH_IS_REVERSED;
        }
        if self.exposure_is_found_by_the_scaler {
            flags |= flag::EXPOSURE_IS_FOUND_BY_THE_SCALER;
        }
        let view = self.view;
        words[word::CAMERA_PLANES] = pair(view.near_plane.to_bits(), view.far_plane.to_bits());
        words[word::ANGLE_AND_FRAME_TIME] = pair(view.vertical_angle.to_bits(), view.seconds_since_the_frame_before.to_bits());
        words[word::FLAGS] = flags;
        words
    }
}

pub const UPSCALE_RESULT_WORD_COUNT: usize = 8;

/// The words the native side counts into. Their address crosses with every upscale, so they
/// must stay where they are: a `static`.
#[repr(transparent)]
#[derive(Debug)]
pub struct UpscaleResultWords([AtomicU64; UPSCALE_RESULT_WORD_COUNT]);

/// Upscales the native side did not encode, by reason. Nothing of such an upscale reached the GPU.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UpscaleRefused {
    pub words: u64,
    pub no_texture: u64,
    /// A texture is not of the size the upscale names.
    pub size_of_a_texture: u64,
    /// The device makes no scaler for these formats and sizes.
    pub no_scaler: u64,
    /// A texture lacks a usage the scaler asks of it.
    pub usage_of_a_texture: u64,
    /// The GPU reported an error for an earlier commit: the scaler is not run after that.
    pub after_a_failed_commit: u64,
}

impl UpscaleRefused {
    pub fn total(&self) -> u64 {
        self.words + self.no_texture + self.size_of_a_texture + self.no_scaler + self.usage_of_a_texture + self.after_a_failed_commit
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UpscaleResults {
    pub encoded: u64,
    pub scalers_made: u64,
    pub refused: UpscaleRefused,
}

impl UpscaleResultWords {
    pub const fn new() -> Self {
        Self([const { AtomicU64::new(0) }; UPSCALE_RESULT_WORD_COUNT])
    }

    pub fn address(&'static self) -> u64 {
        self.0.as_ptr() as u64
    }

    pub fn read(&self) -> UpscaleResults {
        let word = |at: usize| self.0[at].load(Ordering::Relaxed);
        UpscaleResults {
            encoded: word(0),
            scalers_made: word(1),
            refused: UpscaleRefused {
                words: word(2),
                no_texture: word(3),
                size_of_a_texture: word(4),
                no_scaler: word(5),
                usage_of_a_texture: word(6),
                after_a_failed_commit: word(7),
            },
        }
    }
}

impl Default for UpscaleResultWords {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn an_upscale() -> Upscale {
        Upscale {
            colour: TextureHandle(11),
            depth: TextureHandle(12),
            motion: TextureHandle(13),
            output: TextureHandle(14),
            input_size: [1344, 840],
            output_size: [2304, 1440],
            jitter: [0.25, -0.5],
            motion_scale: [1.0, 1.0],
            depth_is_reversed: true,
            exposure_is_found_by_the_scaler: false,
            history_is_dropped: false,
            view: ViewOfAFrame {
                near_plane: 0.1,
                far_plane: 8000.0,
                vertical_angle: 0.9,
                seconds_since_the_frame_before: 0.033,
            },
        }
    }

    #[test]
    fn an_upscale_names_its_four_textures_and_its_sizes_in_halves_of_words() {
        let words = an_upscale().words();
        assert_eq!(&words[..4], &[11, 12, 13, 14]);
        assert_eq!(words[word::INPUT_SIZE], 1344 | 840 << 32);
        assert_eq!(words[word::OUTPUT_SIZE], 2304 | 1440 << 32);
        assert_eq!(
            words[word::JITTER],
            u64::from(0.25f32.to_bits()) | u64::from((-0.5f32).to_bits()) << 32
        );
        assert_eq!(words[word::FLAGS], flag::DEPTH_IS_REVERSED);
    }

    #[test]
    fn an_upscale_says_the_camera_and_the_time() {
        let words = an_upscale().words();
        assert_eq!(words[word::CAMERA_PLANES], pair(0.1f32.to_bits(), 8000.0f32.to_bits()));
        assert_eq!(words[word::ANGLE_AND_FRAME_TIME], pair(0.9f32.to_bits(), 0.033f32.to_bits()));
    }
}
