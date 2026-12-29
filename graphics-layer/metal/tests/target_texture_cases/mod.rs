//! Whole textures for colour targets, made on the device from the layer's descriptions
//! (`native/metal4_target_textures.m`). Memory of the GPU, no work of the GPU.
use crate::gpu_host::TestHost;
use graphics_layer_metal::pixel_format::{ColourPixelFormat, TargetPixelFormat};
use graphics_layer_metal::target_texture::{StorageMode, TARGET_TEXTURE_WORD_COUNT, TargetTextureDescription, TargetTextureMaking, TextureUsage};
use graphics_layer_metal::texture_view::ViewTextureType;
use std::ffi::c_void;

/// `SeamsTestTargetTexture` of the test host.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct MadeByMetal {
    status: u64,
    pixel_format: u64,
    texture_type: u64,
    width: u64,
    height: u64,
    depth: u64,
    layer_count: u64,
    mip_count: u64,
    sample_count: u64,
    usage: u64,
    storage_mode: u64,
    allocated_byte_count: u64,
}

unsafe extern "C" {
    fn graphics_layer_test_host_make_target_texture(host: *mut c_void, words: *const u64) -> MadeByMetal;
}

fn made(host: &TestHost, words: &[u64; TARGET_TEXTURE_WORD_COUNT]) -> MadeByMetal {
    // SAFETY: the host lives; the words are as many as the native side reads.
    unsafe { graphics_layer_test_host_make_target_texture(host.native(), words.as_ptr()) }
}

fn description(pixel_format: ColourPixelFormat, layer_count: u32, mip_count: u32, written_by_programs: bool) -> TargetTextureDescription {
    let always = TextureUsage::RENDER_TARGET
        .with(TextureUsage::SHADER_READ)
        .with(TextureUsage::PIXEL_FORMAT_VIEW);
    TargetTextureDescription {
        pixel_format: TargetPixelFormat::Colour(pixel_format),
        texture_type: match layer_count {
            1 => ViewTextureType::Flat,
            _ => ViewTextureType::FlatArray,
        },
        width: 64,
        height: 32,
        depth: 1,
        layer_count,
        mip_count,
        sample_count: 1,
        making: TargetTextureMaking {
            usage: match written_by_programs {
                true => always.with(TextureUsage::SHADER_WRITE),
                false => always,
            },
            storage_mode: StorageMode::Private,
        },
    }
}

fn assert_made_as_described(host: &TestHost, description: &TargetTextureDescription) {
    let made = made(host, &description.words());
    let what = format!("{description:?}: Metal made {made:?}");
    assert_eq!(made.status, 0, "not made: {what}");
    let said = [
        made.pixel_format,
        made.texture_type,
        made.width,
        made.height,
        made.layer_count,
        made.mip_count,
        made.usage,
        made.storage_mode,
        made.sample_count,
        made.depth,
    ];
    // Metal does not report the usage for atomic operations of a texture it made with it.
    let mut asked = description.words();
    asked[6] &= !TextureUsage::SHADER_ATOMIC.metal_number();
    if description.sample_count > 1 {
        // `MTLTextureType2DMultisample` for the flat type, `MTLTextureType2DMultisampleArray` for the array.
        asked[1] = match description.texture_type {
            ViewTextureType::Flat => 4,
            _ => 8,
        };
    }
    // The rest says the rows of a buffer, which none of these lies in.
    assert_eq!(said, asked[..said.len()], "{what}");
    assert!(made.allocated_byte_count >= description.byte_count_of_the_texels(), "{what}");
}

/// One of every pixel format the layer names for a colour target, flat with one mip and as
/// an array with three mips, as the first kind the layer makes has them: not written by
/// programs.
pub fn a_texture_of_every_format_is_made_as_described(host: &TestHost) {
    for pixel_format in ColourPixelFormat::ALL {
        assert_made_as_described(host, &description(pixel_format, 1, 1, false));
        assert_made_as_described(host, &description(pixel_format, 3, 3, false));
    }
}

/// Every format the layer holds writable by programs is made as a texture programs write,
/// as a target too and as none; the formats of 32-bit whole numbers with atomic operations.
/// A format Metal refuses here is not writable and must leave `programs_may_write`.
pub fn a_texture_programs_write_is_made_in_every_format_held_writable(host: &TestHost) {
    for pixel_format in ColourPixelFormat::ALL.into_iter().filter(|format| format.programs_may_write()) {
        let as_a_target_too = description(pixel_format, 1, 1, true);
        let mut written_alone = TextureUsage::SHADER_READ
            .with(TextureUsage::PIXEL_FORMAT_VIEW)
            .with(TextureUsage::SHADER_WRITE);
        if pixel_format.may_have_atomic_operations() {
            written_alone = written_alone.with(TextureUsage::SHADER_ATOMIC);
        }
        assert_made_as_described(host, &as_a_target_too);
        assert_made_as_described(
            host,
            &TargetTextureDescription {
                making: TargetTextureMaking {
                    usage: written_alone,
                    storage_mode: StorageMode::Private,
                },
                ..as_a_target_too
            },
        );
    }
}

/// Two, four and eight samples a texel, flat and as an array of three, of one mip.
pub fn a_texture_of_samples_is_made_as_described(host: &TestHost) {
    for sample_count in [2, 4, 8] {
        for layer_count in [1, 3] {
            let of_samples = TargetTextureDescription {
                sample_count,
                ..description(ColourPixelFormat::Rgba16Float, layer_count, 1, false)
            };
            assert_made_as_described(host, &of_samples);
        }
    }
}

pub fn a_description_the_maker_does_not_make_whole_makes_nothing(host: &TestHost) {
    const OF_SAMPLES_NOT_MADE: u64 = 6;
    const OF_A_TYPE_NOT_MADE: u64 = 1;
    const OF_AN_EXTENT_NOT_MADE: u64 = 2;
    const OF_A_USAGE_OR_STORAGE_NOT_MADE: u64 = 3;
    let good = description(ColourPixelFormat::Rgba16Float, 1, 1, false).words();
    let with = |word: usize, value: u64| {
        let mut words = good;
        words[word] = value;
        made(host, &words)
    };
    let nothing = |status| MadeByMetal {
        status,
        ..Default::default()
    };
    // A flat texture of two layers; a cube.
    assert_eq!(with(4, 2), nothing(OF_A_TYPE_NOT_MADE));
    assert_eq!(with(1, 5), nothing(OF_A_TYPE_NOT_MADE));
    // No width; more mips than 64 by 32 has (seven).
    assert_eq!(with(2, 0), nothing(OF_AN_EXTENT_NOT_MADE));
    assert_eq!(with(5, 8), nothing(OF_AN_EXTENT_NOT_MADE));
    assert_eq!(with(5, 7).status, 0);
    // Nothing on the GPU writes it; shared memory.
    assert_eq!(with(6, 0x11), nothing(OF_A_USAGE_OR_STORAGE_NOT_MADE));
    assert_eq!(with(7, 0), nothing(OF_A_USAGE_OR_STORAGE_NOT_MADE));
    // No sample, three, sixteen; four with two mips; four written by programs.
    for sample_count in [0, 3, 16] {
        assert_eq!(with(8, sample_count), nothing(OF_SAMPLES_NOT_MADE));
    }
    assert_eq!(with(8, 4).status, 0);
    let mut two_mips = good;
    (two_mips[5], two_mips[8]) = (2, 4);
    assert_eq!(made(host, &two_mips), nothing(OF_SAMPLES_NOT_MADE));
    let mut written = description(ColourPixelFormat::Rgba16Float, 1, 1, true).words();
    written[8] = 4;
    assert_eq!(made(host, &written), nothing(OF_SAMPLES_NOT_MADE));
}
