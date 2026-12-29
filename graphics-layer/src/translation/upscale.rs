//! What the game asks of the upscaler it imports, and which of it Metal's temporal scaler is
//! given. The structures are those of FidelityFX's public interface (`ffx_api.h`,
//! `ffx_upscale.h`), which the game fills: nothing here is a place in the game image.
//!
//! Only what the game asks in our runs is translated. Everything else is named and left to
//! the host, which is counted (`live/upscaling.rs`).
use graphics_layer_metal::upscale::ViewOfAFrame;

pub const HEADER_BYTE_COUNT: usize = 0x10;
pub const CONTEXT_BYTE_COUNT: usize = 0x30;
pub const DISPATCH_BYTE_COUNT: usize = 0x1B0;

/// What a description is of, by the first word of its header.
pub const AN_UPSCALER_IS_MADE: u64 = 0x1_0000;
pub const AN_UPSCALE: u64 = 0x1_0001;

/// The flags an upscaler is made with.
pub mod context_flag {
    pub const HIGH_DYNAMIC_RANGE: u32 = 0x1;
    pub const DEPTH_IS_REVERSED: u32 = 0x8;
    pub const DEPTH_HAS_NO_FAR_PLANE: u32 = 0x10;
    /// The game asks the upscaler to find the exposure itself.
    pub const EXPOSURE_FOUND_BY_THE_UPSCALER: u32 = 0x20;
    /// Motion at the size of the output, motion that holds the jitter, a render size that
    /// changes from frame to frame, and every flag above them are not among these.
    pub const TRANSLATED: u32 = HIGH_DYNAMIC_RANGE | DEPTH_IS_REVERSED | DEPTH_HAS_NO_FAR_PLANE | EXPOSURE_FOUND_BY_THE_UPSCALER;
}

const RESOURCE_BYTE_COUNT: usize = 0x30;
const FIRST_RESOURCE: usize = 0x18;
const WIDTH_IN_A_RESOURCE: usize = 0x10;
const WORDS_AFTER_THE_RESOURCES: usize = FIRST_RESOURCE + 7 * RESOURCE_BYTE_COUNT;

/// The resources of an upscale, in the order of the description.
#[derive(Clone, Copy)]
enum Resource {
    Colour = 0,
    Depth = 1,
    Motion = 2,
    Exposure = 3,
    Reactive = 4,
    TransparencyAndComposition = 5,
    Output = 6,
}

/// The words behind the resources, in the order of the description. The camera's planes and
/// angle, the frame time and the length of a unit stand among them: Metal's scaler takes none.
#[derive(Clone, Copy)]
enum Word {
    JitterX = 0,
    JitterY = 1,
    MotionScaleX = 2,
    MotionScaleY = 3,
    RenderWidth = 4,
    RenderHeight = 5,
    OutputWidth = 6,
    OutputHeight = 7,
    SharpeningIsOn = 8,
    Sharpness = 9,
    MillisecondsSinceTheFrameBefore = 10,
    PreExposure = 11,
    HistoryIsDropped = 12,
    CameraNear = 13,
    CameraFar = 14,
    CameraVerticalAngle = 15,
    Flags = 17,
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn u64_at(bytes: &[u8], at: usize) -> u64 {
    u64::from(u32_at(bytes, at)) | u64::from(u32_at(bytes, at + 4)) << 32
}

pub fn kind_of(header: &[u8; HEADER_BYTE_COUNT]) -> u64 {
    u64_at(header, 0)
}

pub fn flags_of_an_upscaler(description: &[u8; CONTEXT_BYTE_COUNT]) -> u32 {
    u32_at(description, HEADER_BYTE_COUNT)
}

/// One upscale as the game asked it, with the list and the textures by the objects the game
/// named them by.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AskedUpscale {
    pub list: usize,
    pub colour: usize,
    pub depth: usize,
    pub motion: usize,
    pub output: usize,
    pub input_size: [u32; 2],
    pub output_size: [u32; 2],
    pub jitter: [f32; 2],
    pub motion_scale: [f32; 2],
    pub depth_is_reversed: bool,
    /// The upscaler finds the exposure itself. Not so, and the exposure is one: an exposure
    /// texture of the game's is not translated.
    pub exposure_is_found_by_the_upscaler: bool,
    pub history_is_dropped: bool,
    pub view: ViewOfAFrame,
}

/// Why an upscale is not translated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotTranslated {
    AFlagOfTheUpscaler,
    AFlagOfTheUpscale,
    Sharpening,
    AnExposureTextureOfTheGame,
    AMask,
    APreExposure,
    ATextureIsMissing,
    /// The sizes named are not those the colour and the output are described with: the
    /// upscale reads or writes a part of a texture.
    PartOfATexture,
}

pub fn asked_upscale(description: &[u8; DISPATCH_BYTE_COUNT], flags_of_the_upscaler: u32) -> Result<AskedUpscale, NotTranslated> {
    let object = |resource: Resource| u64_at(description, FIRST_RESOURCE + resource as usize * RESOURCE_BYTE_COUNT) as usize;
    let described_size = |resource: Resource| {
        let width = FIRST_RESOURCE + resource as usize * RESOURCE_BYTE_COUNT + WIDTH_IN_A_RESOURCE;
        [u32_at(description, width), u32_at(description, width + 4)]
    };
    let word = |word: Word| u32_at(description, WORDS_AFTER_THE_RESOURCES + word as usize * 4);
    let pair = |first: Word, second: Word| [word(first), word(second)];
    let floats = |first: Word, second: Word| [f32::from_bits(word(first)), f32::from_bits(word(second))];

    if flags_of_the_upscaler & !context_flag::TRANSLATED != 0 {
        return Err(NotTranslated::AFlagOfTheUpscaler);
    }
    if word(Word::Flags) != 0 {
        return Err(NotTranslated::AFlagOfTheUpscale);
    }
    if word(Word::SharpeningIsOn) & 0xFF != 0 && f32::from_bits(word(Word::Sharpness)) > 0.0 {
        return Err(NotTranslated::Sharpening);
    }
    if object(Resource::Exposure) != 0 {
        return Err(NotTranslated::AnExposureTextureOfTheGame);
    }
    if object(Resource::Reactive) != 0 || object(Resource::TransparencyAndComposition) != 0 {
        return Err(NotTranslated::AMask);
    }
    if f32::from_bits(word(Word::PreExposure)) != 1.0 {
        return Err(NotTranslated::APreExposure);
    }
    let textures = [Resource::Colour, Resource::Depth, Resource::Motion, Resource::Output].map(object);
    if textures.contains(&0) {
        return Err(NotTranslated::ATextureIsMissing);
    }
    let input_size = pair(Word::RenderWidth, Word::RenderHeight);
    let output_size = pair(Word::OutputWidth, Word::OutputHeight);
    if input_size != described_size(Resource::Colour) || output_size != described_size(Resource::Output) {
        return Err(NotTranslated::PartOfATexture);
    }
    Ok(AskedUpscale {
        list: u64_at(description, HEADER_BYTE_COUNT) as usize,
        colour: textures[0],
        depth: textures[1],
        motion: textures[2],
        output: textures[3],
        input_size,
        output_size,
        jitter: floats(Word::JitterX, Word::JitterY),
        motion_scale: floats(Word::MotionScaleX, Word::MotionScaleY),
        depth_is_reversed: flags_of_the_upscaler & context_flag::DEPTH_IS_REVERSED != 0,
        exposure_is_found_by_the_upscaler: flags_of_the_upscaler & context_flag::EXPOSURE_FOUND_BY_THE_UPSCALER != 0,
        history_is_dropped: word(Word::HistoryIsDropped) & 0xFF != 0,
        view: ViewOfAFrame {
            near_plane: f32::from_bits(word(Word::CameraNear)),
            far_plane: f32::from_bits(word(Word::CameraFar)),
            vertical_angle: f32::from_bits(word(Word::CameraVerticalAngle)),
            seconds_since_the_frame_before: f32::from_bits(word(Word::MillisecondsSinceTheFrameBefore)) / 1000.0,
        },
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const FLAGS_OF_THE_GAME: u32 = 0x29;

    fn put_u32(description: &mut [u8], at: usize, value: u32) {
        description[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn put_resource(description: &mut [u8], resource: Resource, object: u64, size: [u32; 2]) {
        let at = FIRST_RESOURCE + resource as usize * RESOURCE_BYTE_COUNT;
        description[at..at + 8].copy_from_slice(&object.to_le_bytes());
        put_u32(description, at + WIDTH_IN_A_RESOURCE, size[0]);
        put_u32(description, at + WIDTH_IN_A_RESOURCE + 4, size[1]);
    }

    fn put_word(description: &mut [u8], word: Word, value: u32) {
        put_u32(description, WORDS_AFTER_THE_RESOURCES + word as usize * 4, value);
    }

    /// An upscale as the game asks it in our runs.
    pub(crate) fn description_of_the_game() -> [u8; DISPATCH_BYTE_COUNT] {
        let mut description = [0; DISPATCH_BYTE_COUNT];
        description[..8].copy_from_slice(&AN_UPSCALE.to_le_bytes());
        description[HEADER_BYTE_COUNT..HEADER_BYTE_COUNT + 8].copy_from_slice(&0x7000u64.to_le_bytes());
        put_resource(&mut description, Resource::Colour, 0x1000, [1344, 840]);
        put_resource(&mut description, Resource::Depth, 0x2000, [1344, 840]);
        put_resource(&mut description, Resource::Motion, 0x3000, [1344, 840]);
        put_resource(&mut description, Resource::Output, 0x4000, [2304, 1440]);
        put_word(&mut description, Word::JitterX, 0.25f32.to_bits());
        put_word(&mut description, Word::JitterY, (-0.125f32).to_bits());
        put_word(&mut description, Word::MotionScaleX, 1.0f32.to_bits());
        put_word(&mut description, Word::MotionScaleY, 1.0f32.to_bits());
        put_word(&mut description, Word::RenderWidth, 1344);
        put_word(&mut description, Word::RenderHeight, 840);
        put_word(&mut description, Word::OutputWidth, 2304);
        put_word(&mut description, Word::OutputHeight, 1440);
        put_word(&mut description, Word::PreExposure, 1.0f32.to_bits());
        put_word(&mut description, Word::MillisecondsSinceTheFrameBefore, 32.0f32.to_bits());
        put_word(&mut description, Word::CameraNear, 0.5f32.to_bits());
        put_word(&mut description, Word::CameraFar, 8000.0f32.to_bits());
        put_word(&mut description, Word::CameraVerticalAngle, 0.75f32.to_bits());
        description
    }

    #[test]
    fn the_upscale_of_the_game_is_read_by_the_layout_of_the_library() {
        assert_eq!(WORDS_AFTER_THE_RESOURCES + 18 * 4, DISPATCH_BYTE_COUNT);
        let description = description_of_the_game();
        assert_eq!(kind_of(description[..HEADER_BYTE_COUNT].try_into().unwrap()), AN_UPSCALE);
        assert_eq!(
            asked_upscale(&description, FLAGS_OF_THE_GAME),
            Ok(AskedUpscale {
                list: 0x7000,
                colour: 0x1000,
                depth: 0x2000,
                motion: 0x3000,
                output: 0x4000,
                input_size: [1344, 840],
                output_size: [2304, 1440],
                jitter: [0.25, -0.125],
                motion_scale: [1.0, 1.0],
                depth_is_reversed: true,
                exposure_is_found_by_the_upscaler: true,
                history_is_dropped: false,
                view: ViewOfAFrame {
                    near_plane: 0.5,
                    far_plane: 8000.0,
                    vertical_angle: 0.75,
                    seconds_since_the_frame_before: 0.032,
                },
            })
        );
        let mut dropped = description;
        put_word(&mut dropped, Word::HistoryIsDropped, 0xAB00_0001);
        assert!(asked_upscale(&dropped, 0x21).is_ok_and(|asked| asked.history_is_dropped && !asked.depth_is_reversed));
    }

    #[test]
    fn what_the_scaler_is_not_given_is_named_and_not_translated() {
        let changed = |change: &dyn Fn(&mut [u8])| {
            let mut description = description_of_the_game();
            change(&mut description);
            asked_upscale(&description, FLAGS_OF_THE_GAME)
        };
        for flag in [0x2, 0x4, 0x40, 0x80, 0x100] {
            assert_eq!(
                asked_upscale(&description_of_the_game(), FLAGS_OF_THE_GAME | flag),
                Err(NotTranslated::AFlagOfTheUpscaler)
            );
        }
        assert_eq!(changed(&|d| put_word(d, Word::Flags, 1)), Err(NotTranslated::AFlagOfTheUpscale));
        let sharpened = |d: &mut [u8]| {
            put_word(d, Word::SharpeningIsOn, 1);
            put_word(d, Word::Sharpness, 0.5f32.to_bits());
        };
        assert_eq!(changed(&sharpened), Err(NotTranslated::Sharpening));
        assert!(changed(&|d| put_word(d, Word::SharpeningIsOn, 1)).is_ok());
        assert!(changed(&|d| put_word(d, Word::Sharpness, 0.5f32.to_bits())).is_ok());
        assert_eq!(
            changed(&|d| put_resource(d, Resource::Exposure, 0x5000, [1, 1])),
            Err(NotTranslated::AnExposureTextureOfTheGame)
        );
        assert_eq!(
            changed(&|d| put_resource(d, Resource::Reactive, 0x5000, [1344, 840])),
            Err(NotTranslated::AMask)
        );
        assert_eq!(
            changed(&|d| put_resource(d, Resource::TransparencyAndComposition, 0x5000, [1344, 840])),
            Err(NotTranslated::AMask)
        );
        assert_eq!(
            changed(&|d| put_word(d, Word::PreExposure, 2.0f32.to_bits())),
            Err(NotTranslated::APreExposure)
        );
        assert_eq!(
            changed(&|d| put_resource(d, Resource::Depth, 0, [1344, 840])),
            Err(NotTranslated::ATextureIsMissing)
        );
        assert_eq!(
            changed(&|d| put_word(d, Word::RenderWidth, 1280)),
            Err(NotTranslated::PartOfATexture)
        );
        assert_eq!(changed(&|d| put_word(d, Word::OutputHeight, 0)), Err(NotTranslated::PartOfATexture));
    }
}
