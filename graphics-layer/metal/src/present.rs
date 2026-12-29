//! The picture of a frame drawn into the drawable by a list of ours: the present list, and the
//! results the native side counts for it (`native/metal4_present.h`, where both are described).
use crate::list::{PipelineHandle, RenderStage};
use crate::pass_list::PassListRecorder;
use crate::render_pass::{AtEnd, AtStart, ColourTarget, PassCommand, PassTargets, PrimitiveType, TextureHandle, TexturePart};
use crate::words::RecordedList;
use std::sync::atomic::{AtomicU64, Ordering};

/// How far the pipelines asked for at one time are made. Nothing asked: none is being made.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct PipelinesBeingMade {
    pub made: u64,
    pub asked: u64,
}

/// What the panel over the frame says of the game's last frame (`native/metal4_panel.h`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct SaidOfAFrame {
    pub draws: u64,
    pub triangles: u64,
    pub render_passes: u64,
    pub compute_passes: u64,
    pub pipelines: PipelinesBeingMade,
}

/// What a present list names by: whatever is shown in the frame the list is encoded for.
pub const PICTURE: TextureHandle = TextureHandle(1);
pub const DRAWABLE: TextureHandle = TextureHandle(2);
/// The pipeline that draws the picture into the drawable (`native/metal4_picture_program.h`):
/// its vertex stage makes one triangle over the whole viewport of the three vertices it is
/// given, and its fragment stage reads the picture at `BINDING_OF_THE_PICTURE`.
pub const PIPELINE: PipelineHandle = PipelineHandle(3);
/// The texture binding of the fragment stage's argument table the pipeline reads the picture at.
pub const BINDING_OF_THE_PICTURE: u32 = 0;
const VERTEX_COUNT_OF_THE_TRIANGLE: u32 = 3;
const BLACK: [f64; 4] = [0.0, 0.0, 0.0, 1.0];

/// The list that draws the picture of a frame into its drawable. Where the picture lies there
/// the native side decides when it encodes the list, from the two textures (the picture keeps
/// its shape, in the middle); around it the drawable is black.
pub fn present_list() -> RecordedList {
    let targets = PassTargets {
        colours: vec![Some(ColourTarget {
            part: TexturePart {
                texture: DRAWABLE,
                mip_level: 0,
                layer: 0,
            },
            at_start: AtStart::Cleared(BLACK),
            at_end: AtEnd::Stored,
        })],
        depth: None,
        array_length: 0,
    };
    let mut recorder = PassListRecorder::new(&targets);
    recorder.record(PassCommand::SetPipeline(PIPELINE));
    recorder.record(PassCommand::SetStageTexture {
        stage: RenderStage::Fragment,
        binding: BINDING_OF_THE_PICTURE,
        texture: PICTURE,
    });
    recorder.record(PassCommand::Draw {
        primitive: PrimitiveType::Triangle,
        first_vertex: 0,
        vertex_count: VERTEX_COUNT_OF_THE_TRIANGLE,
        instance_count: 1,
        first_instance: 0,
    });
    recorder.finish()
}

pub const PRESENT_RESULT_WORD_COUNT: usize = 14;

/// The names of the native headers for the words, in their order, for the test that holds the
/// files together: those of `metal4_present.h`, then those of `metal4_frames_between.h`.
pub const NATIVE_NAMES_OF_THE_WORDS: [&str; 7] = [
    "GRAPHICS_LAYER_PRESENT_SHOWN",
    "GRAPHICS_LAYER_PRESENT_LIST_REFUSED",
    "GRAPHICS_LAYER_PRESENT_NO_DRAWABLE",
    "GRAPHICS_LAYER_PRESENT_NO_PIPELINE",
    "GRAPHICS_LAYER_PRESENT_NO_COMMAND_BUFFER",
    "GRAPHICS_LAYER_PRESENT_BETWEEN_SHOWN",
    "GRAPHICS_LAYER_PRESENT_BETWEEN_NOT_SHOWN",
];
pub const NATIVE_NAME_OF_THE_FIRST_WORD_OF_THE_FRAMES_BETWEEN: &str = "GRAPHICS_LAYER_PRESENT_WORDS_OF_THE_FRAMES_BETWEEN";
pub const NATIVE_NAMES_OF_THE_WORDS_OF_THE_FRAMES_BETWEEN: [&str; 7] = [
    "GRAPHICS_LAYER_BETWEEN_MADE",
    "GRAPHICS_LAYER_BETWEEN_INTERPOLATORS_MADE",
    "GRAPHICS_LAYER_BETWEEN_HISTORY_BEGUN",
    "GRAPHICS_LAYER_BETWEEN_NOTHING_KEPT",
    "GRAPHICS_LAYER_BETWEEN_NO_INTERPOLATOR",
    "GRAPHICS_LAYER_BETWEEN_USAGE_OF_A_TEXTURE",
    "GRAPHICS_LAYER_BETWEEN_NO_TEXTURE",
];
const FIRST_WORD_OF_THE_FRAMES_BETWEEN: usize = NATIVE_NAMES_OF_THE_WORDS.len();

/// The words the native side counts into. Their address crosses with every frame, so they
/// must stay where they are: a `static`.
#[repr(transparent)]
#[derive(Debug)]
pub struct PresentResultWords([AtomicU64; PRESENT_RESULT_WORD_COUNT]);

/// Frames not shown, by reason: nothing of such a frame was committed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NotShown {
    /// The list was not sound or no present list.
    pub list_refused: u64,
    /// The screen had no free pictures, or no drawable came for a frame that was committed.
    pub no_drawable: u64,
    /// No pipeline was made for the drawable's format.
    pub no_pipeline: u64,
    /// The queue gave no command buffer.
    pub no_command_buffer: u64,
}

/// The frames made in between two pictures.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FramesBetween {
    /// Shown in front of their picture.
    pub shown: u64,
    /// Made and not shown: no drawable, or the next frame was finished already.
    pub not_shown: u64,
    pub made: u64,
    pub interpolators_made: u64,
    /// Encoded, and not for showing: the first picture of a history.
    pub history_begun: u64,
    /// Not made: no upscale kept depth and motion since the frame before.
    pub nothing_kept: u64,
    /// Not made: the device makes no interpolator for these formats and sizes.
    pub no_interpolator: u64,
    /// Not made: a texture lacks a usage the interpolator asks of it.
    pub usage_of_a_texture: u64,
    /// Not made: a texture of the native side's own was not made, or depth and motion differ
    /// in size.
    pub no_texture: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PresentResults {
    /// Frames committed and handed to the screen.
    pub shown: u64,
    pub not_shown: NotShown,
    pub frames_between: FramesBetween,
}

impl PresentResultWords {
    pub const fn new() -> Self {
        Self([const { AtomicU64::new(0) }; PRESENT_RESULT_WORD_COUNT])
    }

    pub fn address(&'static self) -> *const AtomicU64 {
        self.0.as_ptr()
    }

    pub fn read(&self) -> PresentResults {
        let word = |index: usize| self.0[index].load(Ordering::Relaxed);
        let between = |index: usize| word(FIRST_WORD_OF_THE_FRAMES_BETWEEN + index);
        PresentResults {
            shown: word(0),
            not_shown: NotShown {
                list_refused: word(1),
                no_drawable: word(2),
                no_pipeline: word(3),
                no_command_buffer: word(4),
            },
            frames_between: FramesBetween {
                shown: word(5),
                not_shown: word(6),
                made: between(0),
                interpolators_made: between(1),
                history_begun: between(2),
                nothing_kept: between(3),
                no_interpolator: between(4),
                usage_of_a_texture: between(5),
                no_texture: between(6),
            },
        }
    }
}

impl Default for PresentResultWords {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pass_list::{InPass, read_pass_list};

    #[test]
    fn the_picture_is_drawn_with_one_triangle_into_a_drawable_cleared_black() {
        let read = read_pass_list(present_list().words(), 0).unwrap();
        let colour = read.targets.colours[0].unwrap();
        assert_eq!((read.targets.colours.len(), read.targets.depth), (1, None));
        assert_eq!(
            (colour.part.texture, colour.at_start, colour.at_end),
            (DRAWABLE, AtStart::Cleared(BLACK), AtEnd::Stored)
        );
        let picture = PassCommand::SetStageTexture {
            stage: RenderStage::Fragment,
            binding: 0,
            texture: PICTURE,
        };
        let triangle = PassCommand::Draw {
            primitive: PrimitiveType::Triangle,
            first_vertex: 0,
            vertex_count: 3,
            instance_count: 1,
            first_instance: 0,
        };
        assert_eq!(
            read.commands,
            [
                InPass::Pass(PassCommand::SetPipeline(PIPELINE)),
                InPass::Pass(picture),
                InPass::Pass(triangle)
            ]
        );
    }
}
